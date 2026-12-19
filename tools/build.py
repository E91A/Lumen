import argparse
import subprocess
import tempfile
from pathlib import Path
from samples import bundle
from assets import prepare
import optical
import web_engine
import distribution
from boot import MBR_BIN, STAGE2_BIN, UEFI_BOOT_BIN, build_bootloaders

from guard import image_digest
from compiler import path_flags, check_paths
from paths import CHECKS, EFI, IMAGE, INSTALLER, MEDIA, ROOT, TARGET

def build(diagnostics=False, app=(), kernel_only=False, quick=False, trace_apps=False):
    release = not any((diagnostics, app, kernel_only, quick, trace_apps))
    before = distribution.source_digest() if release else None
    if quick:
        kernel_only = True
    if kernel_only:
        if app:
            raise ValueError("A kernel-only rebuild cannot change the app catalog.")
        if (
            not (ROOT / "out/bundle.rs").is_file()
            or not MEDIA.is_file()
            or not web_engine.BINARY.is_file()
            or not MBR_BIN.is_file()
            or not STAGE2_BIN.is_file()
            or not UEFI_BOOT_BIN.is_file()
        ):
            raise ValueError("Perform a complete build first.")
    else:
        prepare()
        bundle(app)
        web_engine.build()
        build_bootloaders()
    features = "diagnostics" if diagnostics else "kernel"
    if trace_apps:
        if not quick or diagnostics:
            raise ValueError("App tracing is only available in a quick developer build")
        features += ",trace-apps"
    profile = "iterate" if quick else "release"
    binary = EFI.parent.parent / profile / EFI.name
    config = ["--config", "tools/iterate.toml"] if quick else path_flags(TARGET)
    subprocess.run(
        [
            "cargo",
            "build",
            *config,
            "--profile",
            profile,
            "--offline",
            "--locked",
            "--target",
            TARGET,
            "--features",
            features,
            "--bin",
            "lumen",
        ],
        cwd=ROOT,
        check=True,
    )
    data = binary.read_bytes()
    if not quick and not app:
        check_paths(data)

    generated = ROOT / "assets/generated"
    for resource in [
        generated / "unicode.bin",
        generated / "extended.bin",
        generated / "type.bin",
        generated / "icons.pal",
        generated / "symbols.rows",
        *generated.glob("wall*.rows"),
        web_engine.BINARY,
    ]:
        if data.count(resource.read_bytes()) != 1:
            raise ValueError(f"Expected one embedded copy of {resource.name}")
    if not kernel_only:
        subprocess.run(
            [
                "cargo",
                "build",
                "--release",
                "--offline",
                "--locked",
                "--features",
                "media",
                "--bin",
                "lumen-media",
            ],
            cwd=ROOT,
            check=True,
        )
    outputs = [(CHECKS, "lab")] if diagnostics else [(INSTALLER, "setup"), (IMAGE, "lab")]
    for output, kind in outputs:
        with tempfile.TemporaryDirectory(dir=output.parent) as temp:
            image = Path(temp) / output.name
            subprocess.run(
                [MEDIA, kind, binary, image, MBR_BIN, STAGE2_BIN, UEFI_BOOT_BIN],
                cwd=ROOT,
                check=True,
            )
            digest = image_digest(image)
            manifest = image.with_suffix(".sha256")
            manifest.write_text(digest + "\n", encoding="ascii")
            image.replace(output)
            manifest.replace(output.with_suffix(".sha256"))
        print(f"{output.name}  EFI {len(data):,} bytes  Disk SHA256 {digest}", flush=True)
    if not diagnostics:
        optical.build()
    if release:
        distribution.stamp(before)
    return outputs[0][0]

if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--quick",
        action="store_true",
        help="Fast kernel-only test build without link-time optimization",
    )
    parser.add_argument("--diagnostics", action="store_true")
    parser.add_argument(
        "--trace-apps",
        action="store_true",
        help="Log app service names and guest CPU fault details for local debugging",
    )
    parser.add_argument(
        "--kernel-only",
        action="store_true",
        help="Developer rebuild using previous samples, artwork and media formatter",
    )
    parser.add_argument("--app", action="append", type=Path, default=[])
    build(**vars(parser.parse_args()))
