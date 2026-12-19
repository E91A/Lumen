import argparse
from datetime import datetime, timezone
import json
import os
import subprocess
import sys
import time

from guard import image_digest
from distribution import source_digest
from optical import ISO
from web.link import CARDS
from paths import INSTALLER as IMAGE, OUT, ROOT, TARGET

def commands(options):
    def python(script, *args):
        return [sys.executable, f"tools/{script}.py", *args]

    yield "Format kernel", ["cargo", "fmt", "--all", "--check"]
    yield (
        "Format artwork tool",
        ["cargo", "fmt", "--manifest-path", "tools/art/Cargo.toml", "--check"],
    )
    web = ["--manifest-path", "crates/internet/Cargo.toml"]
    crates = (
        ("boot-common", ["--manifest-path", "crates/boot-common/Cargo.toml"], "target"),
        ("internet", web, "target"),
        ("page protocol", ["--manifest-path", "crates/page-wire/Cargo.toml"], "target"),
        ("renderer", ["--manifest-path", "crates/web-engine/Cargo.toml"], "target/page"),
    )
    for name, manifest, _ in crates:
        yield f"Format {name}", ["cargo", "fmt", *manifest, "--check"]
    for name in ("boot-uefi", "boot-bios"):
        yield (
            f"Format {name}",
            ["cargo", "fmt", "--manifest-path", f"crates/{name}/Cargo.toml", "--check"],
        )
    if not options.built:
        yield "Build diagnostics", python("build", "--diagnostics")
        yield "Build release", python("build")
    yield "Portable Rust tests", ["cargo", "test", "--tests", "--offline", "--locked"]
    for name, manifest, dest in crates:
        yield (
            f"Test {name}",
            ["cargo", "test", "--offline", "--locked", *manifest, "--target-dir", dest],
        )
    yield (
        "Test BIOS transfers",
        [
            "cargo",
            "test",
            "--offline",
            "--locked",
            "--manifest-path",
            "crates/boot-bios/Cargo.toml",
            "--target-dir",
            "target/boot",
        ],
    )
    lint = ["cargo", "clippy", "--locked", "--offline"]
    strict = ["--", "-D", "warnings"]
    yield "Lint tests", lint + ["--tests"] + strict
    for name, manifest, dest in crates:
        yield (
            f"Lint {name}",
            lint + manifest + ["--target-dir", dest, "--all-targets", "--release"] + strict,
        )
    yield (
        "Lint media formatter",
        lint + ["--features", "media", "--bin", "lumen-media", "--release"] + strict,
    )
    for features in ("kernel", "diagnostics"):
        yield (
            f"Lint {features}",
            lint
            + ["--target", TARGET, "--features", features, "--bin", "lumen", "--release"]
            + strict,
        )
    for name in ("boot-uefi", "boot-bios"):
        yield (
            f"Lint {name}",
            lint
            + [
                "--manifest-path",
                f"crates/{name}/Cargo.toml",
                "--target-dir",
                "target/boot",
                "--target",
                TARGET,
                "--release",
            ]
            + strict,
        )
    yield (
        "Lint artwork tool",
        lint
        + ["--manifest-path", "tools/art/Cargo.toml", "--target-dir", "target/art", "--release"]
        + strict,
    )
    yield "Import and web policies", python("test_policy")
    yield "Page script policy", python("test_web_dom")
    yield "Browser survey measurements", python("test_web_measure")
    yield "External game consent", python("test_games")
    yield "Boot release", python("launch", "--check")
    yield "BIOS/UEFI bootloader, menu, and dual-boot", python("boot_test")
    yield "CPU and binary compatibility", python("kernel_test")
    if options.full:
        yield (
            "Low memory desktop and browser",
            python("ram_test", "--ram", "128", "--ram", "96", "--web"),
        )
        yield "HTML, CSS, JS and page isolation", python("web_engine_test")
        yield "Tracker filtering on an isolated network", python("tracking_test")
        yield (
            "Browser and encrypted profile at 128 MiB",
            python("profile_web_test", *(["--live"] if options.live else [])),
        )
        yield (
            "VirtIO desktop, browser and encrypted profile at 128 MiB",
            python("profile_web_test", "--virtio", *(["--live"] if options.live else [])),
        )
        yield (
            "Guest memory and input timings",
            python("performance_test", "--name", "current", "--trials", "5"),
        )
        for name, script in (
            ("Input and notes", "interact"),
            ("File manager", "files_test"),
            ("Offline file scanning", "file_scan_test"),
            ("Windows executables from disk", "volume_test"),
            ("Win32 GUI from disk", "window_test"),
            ("Win32 edit controls and keyboard focus", "form_test"),
            ("Win32 graphical stopwatch", "stopwatch_test"),
            ("Windows application runtime", "program_test"),
            ("Original TinyCC Windows binaries and private DLLs", "tcc_test"),
            ("NTFS file access and Windows programs", "ntfs_test"),
            ("Isolated simultaneous Windows apps", "multitask_test"),
            ("Pointer and idle", "pointer_test"),
            ("Profile faults", "recovery_test"),
            ("Native installation and encrypted profile", "install_test"),
            ("Windows game handoff", "games_test"),
        ):
            yield name, python(script)
        for card in ("qemu-xhci", "nec-usb-xhci"):
            yield f"USB input {card}", python("usb_test", "--card", card)
        yield "USB read-only disk and app execution", python("volume_test", "--usb")
        yield "exFAT USB disk and app execution", python("volume_test", "--usb", "--exfat")
        yield "Encrypted program library and reboot", python("library_test")
        for driver in ("sata", "nvme", "virtio"):
            yield f"Install and reboot {driver}", python("install_test", "--controller", driver)
        yield "VirtIO disk refusal checks", python("virtio_test")
        for card in ("std", "virtio", "vmware", "cirrus", "qxl"):
            yield f"Display {card}", python("display_test", "--adapter", card)
        yield "Audio and VGA modes", python("hardware_test")
        for card in ("virtio", "vmware"):
            yield f"Modes {card}", python("hardware_test", "--sound", "hda", "--graphics", card)
        for card in ("hda", "ich6", "ac97"):
            yield f"App sound {card}", python("audio_test", "--sound", card)
        for card in (*CARDS, "serial"):
            yield f"Private link {card}", python("browser_test", "--transport", card)
    if options.full or options.live:
        yield (
            "Native web and network policy",
            python("native_test", *(["--live"] if options.live else [])),
        )
    if options.live:
        yield "Live HTTPS through the host", python("browser_test", "--live")

    yield "Final release boot", python("launch", "--check")

def verify(options):
    OUT.mkdir(exist_ok=True)
    env = {**os.environ, "CARGO_INCREMENTAL": "0", "PYTHONDONTWRITEBYTECODE": "1"}
    result = {
        "started_utc": datetime.now(timezone.utc).isoformat(),
        "full": options.full,
        "live": options.live,
        "checks": [],
        "source_sha256": source_digest(),
    }
    report = OUT / ("verification.json" if options.full else "smoke.json")
    for title, command in commands(options):
        print(f"\n--- {title} ---", flush=True)
        started = time.monotonic()
        try:
            code = subprocess.run(command, cwd=ROOT, env=env, timeout=1800).returncode
        except subprocess.TimeoutExpired:
            code = -1
        result["checks"].append(
            {"name": title, "code": code, "seconds": round(time.monotonic() - started, 2)}
        )
        if code and (title.startswith("Build ") or options.fail_fast):
            break
    failed = [check["name"] for check in result["checks"] if check["code"]]
    if result["source_sha256"] != source_digest():
        failed.append("Sources changed during verification")
    result.update(
        finished_utc=datetime.now(timezone.utc).isoformat(),
        passed=not failed,
        image_sha256=image_digest(IMAGE) if IMAGE.is_file() else None,
        iso_sha256=image_digest(ISO) if ISO.is_file() else None,
    )
    report.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(f"\n{len(result['checks']) - len(failed)} of {len(result['checks'])} checks passed")
    if failed:
        print("Failed checks", ", ".join(failed))
        return 1
    return 0

if __name__ == "__main__":
    parser = argparse.ArgumentParser(
        description="Windows verification entry point. Every VM uses a disposable data disk."
    )
    parser.add_argument(
        "--full", action="store_true", help="Run the full virtual hardware and desktop suite"
    )
    parser.add_argument(
        "--live", action="store_true", help="Also request the public IANA home page over HTTPS"
    )
    parser.add_argument(
        "--built", action="store_true", help="Use existing release and diagnostic images"
    )
    parser.add_argument("--fail-fast", action="store_true")
    sys.exit(verify(parser.parse_args()))
