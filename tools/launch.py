import argparse
import subprocess
import tempfile
import sys
from pathlib import Path

import games
import acceleration
from attachments import choose
from paths import INSTALLER, OUT, ROOT
from machine import SYSTEM_DISK, build_matches, pc
from contextlib import nullcontext
import time
from vm import AUDIO_CARDS, CONTROLLERS, Guest, QEMU, command
from web.bridge import Channel, Gateway
from web.link import CARDS

def choose_media(ready, live, *, interactive, prompt=input):
    if live:
        return INSTALLER, None
    if not ready:
        return INSTALLER, SYSTEM_DISK
    if interactive and INSTALLER.is_file() and not build_matches(INSTALLER, SYSTEM_DISK):
        print("\nThe project build differs from your installed Lumen PC.")
        print("  1   Try the current build without attaching your saved disk")
        print("  2   Boot the installed version with your saved files")
        while True:
            try:
                reply = prompt("Choose 1 or 2, or press Enter to try the current build > ").strip()
            except EOFError:
                break
            if reply in ("", "1"):
                return INSTALLER, None
            if reply == "2":
                break
    return None, SYSTEM_DISK

def network_options(offline=False, windows_tools=False, native_network=None):
    if offline:
        return False, None
    if windows_tools:
        return True, None
    return False, native_network or "e1000"

def main():
    parser = argparse.ArgumentParser(description="Start Lumen in its own virtual PC.")
    parser.add_argument(
        "--check", action="store_true", help="Boot the live desktop without a writable disk"
    )
    parser.add_argument(
        "--app", action="append", type=Path, default=[], help="Offer an EXE in Files this session"
    )
    parser.add_argument(
        "--choose", action="store_true", help="Pick Windows programs in a native dialog"
    )
    boot = parser.add_mutually_exclusive_group()
    boot.add_argument("--live", action="store_true", help="Boot setup with no target disk attached")
    boot.add_argument(
        "--installed", action="store_true", help="Boot the saved PC without a version prompt"
    )
    parser.add_argument(
        "--accel",
        choices=acceleration.CHOICES,
        default="auto",
        help="Use available Windows hardware acceleration or fall back to software",
    )
    parser.add_argument("--ram", type=int, default=128, help="Guest memory in MiB (default 128)")
    backend = parser.add_mutually_exclusive_group()
    backend.add_argument(
        "--native-network",
        choices=CARDS,
        help="Choose Lumen's native Ethernet adapter (default e1000)",
    )
    backend.add_argument(
        "--windows-tools",
        action="store_true",
        help="Offer optional host web reader and Windows game handoff",
    )
    parser.add_argument("--offline", action="store_true", help="Disconnect all network adapters")
    parser.add_argument(
        "--no-games", action="store_true", help="Disable the Windows client handoff"
    )
    parser.add_argument(
        "--network",
        choices=(*CARDS, "serial"),
        default="e1000",
        help="Private browser link. No host routing or LAN access.",
    )
    parser.add_argument(
        "--controller",
        choices=CONTROLLERS,
        default="ide",
        help="Virtual controller for the independent system disk",
    )
    parser.add_argument(
        "--firmware",
        choices=("uefi", "bios"),
        default="uefi",
        help="Select virtual PC firmware: uefi (EDK II) or bios (Legacy SeaBIOS)",
    )
    parser.add_argument(
        "--graphics",
        choices=["std", "virtio", "vmware", "qxl", "cirrus"],
        default="std",
        help="Select the QEMU graphics adapter",
    )
    parser.add_argument(
        "--sound",
        choices=AUDIO_CARDS,
        default="hda",
        help="Select an output controller or disable sound with off",
    )
    args = parser.parse_args()
    if args.choose:
        picked = choose()
        if not picked:
            return
        args.app.extend(picked)
    if not (QEMU / "qemu-system-x86_64.exe").is_file():
        raise FileNotFoundError("Run python tools/setup.py once to prepare the portable VM.")
    accel = acceleration.choose(args.accel)
    print(
        "CPU acceleration  " + ("WHPX hardware" if accel == "whpx" else "TCG software"), flush=True
    )
    connected, native = network_options(args.offline, args.windows_tools, args.native_network)
    if args.check:
        with Guest(
            image=INSTALLER,
            ram=args.ram,
            accel=accel,
            apps=args.app,
            controller=args.controller,
            firmware=args.firmware,
            graphics=args.graphics,
            sound=args.sound,
            transport=args.network,
            native=native,
            web=Gateway() if connected else None,
        ) as guest:
            guest.wait("SETUP page=Welcome", timeout=120)
            guest.capture("setup")
            guest.key("down")
            guest.key("ret")
            guest.wait("SETUP live", timeout=30)
            guest.wait("DESKTOP ready", timeout=90)
            if connected or native:
                guest.wait("READER response=status", timeout=15)
            log = guest.log()
            if "TEST samples=" in log or "APP start=" in log or "PROFILE writable=false" not in log:
                raise RuntimeError(f"Unexpected live boot\\n{log[-900:]}")
            time.sleep(3)
            guest.capture("desktop")
            print(log[-580:])
            print("PASS  standalone setup and live desktop without any data disk")
        return
    print("Click the virtual PC. Ctrl+Alt+G releases the mouse.", flush=True)
    clients = games.installed() if connected and not args.no_games else 0
    with (
        tempfile.TemporaryDirectory(dir=OUT) as work,
        nullcontext(False) if args.live else pc() as ready,
    ):
        image, system = choose_media(
            ready, args.live, interactive=not args.installed and sys.stdin.isatty()
        )
        if system is None:
            print("Choose Try without installing. This session has no saved disk.", flush=True)
        elif image is not None:
            print("Choose Install Lumen for this blank PC, or try without installing.", flush=True)
        else:
            print("Starting the installed Lumen PC.", flush=True)
        launch = command(
            True,
            image,
            None,
            Path(work),
            args.app,
            controller=args.controller,
            system=system,
            firmware=args.firmware,
            graphics=args.graphics,
            sound=args.sound,
            native=native,
            ram=args.ram,
            accel=accel,
        )
        launch.extend(games.arguments(clients))
        if args.app:
            print("Look in Files > Programs for the imported copies.", flush=True)
        web = Channel(transport=args.network) if connected else None
        if web:
            launch.extend(web.arguments())
        with subprocess.Popen(launch, cwd=ROOT) as proc:
            try:
                if web:
                    web.attach(proc)
                result = proc.wait()
            finally:
                if proc.poll() is None:
                    proc.terminate()
    if result and not games.complete(result, clients):
        raise subprocess.CalledProcessError(result, launch)

if __name__ == "__main__":
    try:
        main()
    except (OSError, RuntimeError, subprocess.CalledProcessError, ValueError) as error:
        print(f"Lumen stopped. {error}", file=sys.stderr)
        sys.exit(1)
