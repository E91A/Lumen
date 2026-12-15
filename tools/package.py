from hashlib import sha256
import json
from pathlib import Path
import shutil
import tempfile
import zipfile

from compiler import check_paths
from distribution import STAMP, regular, sources, source_digest
from guard import image_digest, verify_image
from machine import CONFIG_OFFSET
import notices
import optical
from paths import INSTALLER, OUT, ROOT
from samples import SAMPLES

ARCHIVE = OUT / "Lumen-0.1.zip"
SCREENS = (
    "desktop",
    "setup",
    "setup-drive",
    "installed",
    "unlock",
    "drive-files",
    "web-start",
    "web-temperature",
    "tracking-rules",
    "saved-programs",
    "three-processes",
    "win32-window",
    "win32-form",
    "stopwatch",
    "security",
    "scan-program",
    "settings",
    "ntfs-files",
    "tinycc-version-library-64",
)
DOCS = (
    "README.md",
    "docs/browser.md",
    "docs/browser-results.md",
    "docs/compatibility.md",
    "docs/development.md",
    "docs/games.md",
    "docs/hardware.md",
    "docs/performance.md",
    "docs/security.md",
    "docs/third-party.md",
    "docs/NOTICES.txt",
    "docs/upstream/Python-3.13-LICENSE.txt",
    "docs/design/prompts.md",
    "docs/design/studio.png",
)
REPORTS = (
    "performance-baseline.json",
    "performance-optimized.json",
    "performance-current.json",
    "release.json",
    "verification.json",
)

def validate():
    verify_image(INSTALLER)
    verify_image(optical.ISO)
    bundle = (OUT / "bundle.rs").read_text()
    if bundle.count("App::bundled(") != len(SAMPLES) or "App::imported(" in bundle:
        raise ValueError("Use a default release without any imported programs.")
    expected = {
        "source_sha256": source_digest(),
        "iso_sha256": image_digest(optical.ISO),
        "image_sha256": image_digest(INSTALLER),
    }
    stamp = json.loads(regular(STAMP).read_bytes())
    report = json.loads(regular(OUT / "verification.json").read_bytes())
    if stamp != expected or any(report.get(k) != v for k, v in expected.items()):
        raise ValueError("Rebuild and verify the current release before packaging.")
    if (
        not report["full"]
        or not report["passed"]
        or not report["checks"]
        or any(row["code"] != 0 for row in report["checks"])
    ):
        raise ValueError("A successful full verification run is required.")
    perf = json.loads(regular(OUT / "performance-current.json").read_bytes())
    if perf["image_sha256"] != expected["iso_sha256"]:
        raise ValueError("Benchmark data refers to a different ISO.")
    check_media()
    return report["live"]

def check_media():
    with INSTALLER.open("rb") as disk, optical.ISO.open("rb") as iso:
        disk.seek(CONFIG_OFFSET)
        cfg = disk.read(512)
        length = int.from_bytes(cfg[28:32], "little")
        if not (
            cfg.startswith(b"LUMENC02\x01")
            and sha256(cfg[:64]).digest() == cfg[64:96]
            and 512 <= length <= 48 * 1024 * 1024
        ):
            raise ValueError("Expected standalone setup media.")
        kernel = disk.read(length)
        if sha256(kernel).digest() != cfg[32:64] or kernel[:2] != b"MZ":
            raise ValueError("Boot image digest mismatch.")
        check_paths(kernel)
        disk.seek(optical.ESP_START)
        iso.seek(optical.BLOCK * optical.BOOT)
        for _ in range(optical.ESP_BYTES // (1024 * 1024)):
            data = disk.read(1024 * 1024)
            if len(data) != 1024 * 1024 or iso.read(len(data)) != data:
                raise ValueError("The raw and optical images have different boot partitions.")
        if iso.read(1) or any(disk.read(512)):
            raise ValueError("Unexpected media data beyond the boot partition.")

def documentation(live):
    docs = ROOT / "docs"
    screens = docs / "screens"
    screens.mkdir(exist_ok=True)
    (docs / "NOTICES.txt").write_text(notices.render(), encoding="utf-8", newline="\n")
    files = [regular(ROOT / name) for name in DOCS]
    files.extend(regular(notices.UPSTREAM / name) for name in notices.FALLBACKS)
    for name in (*SCREENS, *(("native-e1000",) if live else ())):
        original = regular(OUT / (name + ".png"))
        target = screens / original.name
        if target.exists():
            regular(target)
        if target.is_symlink() or screens.is_junction() or screens.is_symlink():
            raise ValueError("Unexpected linked documentation path.")
        shutil.copyfile(original, target)
        files.append(regular(target))
    return files

def package():
    live = validate()
    members = sources() + documentation(live)
    members.extend(regular(OUT / name) for name in REPORTS)
    members.extend(
        regular(file)
        for file in (
            INSTALLER,
            INSTALLER.with_suffix(".sha256"),
            optical.ISO,
            optical.ISO.with_suffix(".iso.sha256"),
        )
    )
    entries = {"Lumen/" + path.relative_to(ROOT).as_posix(): path for path in members}
    if len(entries) != len(members) or len({k.casefold() for k in entries}) != len(entries):
        raise ValueError("Duplicate release path")
    with tempfile.TemporaryDirectory(dir=OUT) as tmp:
        target = Path(tmp) / ARCHIVE.name
        with zipfile.ZipFile(
            target, "x", compression=zipfile.ZIP_DEFLATED, compresslevel=8
        ) as archive:
            for name, path in sorted(entries.items()):
                with archive.open(name, "w") as file, path.open("rb") as source:
                    shutil.copyfileobj(source, file, 1024 * 1024)
        with zipfile.ZipFile(target) as archive:
            if set(archive.namelist()) != set(entries):
                raise ValueError("Archive contents do not match the allowlist.")
            for name, path in entries.items():
                with archive.open(name) as stream:
                    digest = sha256()
                    while block := stream.read(1024 * 1024):
                        digest.update(block)
                    if digest.hexdigest() != image_digest(path):
                        raise ValueError(f"Archive verification failed for {name}")

        validate()
        target.replace(ARCHIVE)
    digest = image_digest(ARCHIVE)
    ARCHIVE.with_suffix(".zip.sha256").write_text(digest + "\n", encoding="ascii")
    print(f"PASS  {len(members)} files, {ARCHIVE.stat().st_size:,} bytes, SHA256 {digest}")

if __name__ == "__main__":
    package()
