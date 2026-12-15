import argparse
from pathlib import Path
import re
import tempfile
import time

from install_test import PASSPHRASE, choose, shutdown, step
from machine import create_disk, installed
from optical import ISO
from paths import OUT
from vm import Guest

def install(target, machine):
    create_disk(target)
    with Guest(image=ISO, system=target, **machine) as guest:
        choose(guest)
        step(guest, "Complete", timeout=250)
        guest.key("down")
        guest.key("ret")
        step(guest, "Power")
        guest.key("tab")
        guest.key("ret")
        shutdown(guest)
    if not installed(target):
        raise AssertionError("The test machine did not verify")

def exercise(g, live):
    step(g, "Create", timeout=150)
    g.type_text(PASSPHRASE + "\n")
    step(g, "Repeat")
    g.type_text(PASSPHRASE + "\n")
    g.wait("DESKTOP ready", timeout=180)
    g.wait("PROFILE encrypted=true")
    g.wait("READER response=status")
    if g.controller == "virtio":
        g.wait("GPU virtio 2D ready")
        g.wait("READER transport=Virtio Ethernet")
        g.wait("DRIVE bus=VirtIO")
    used = re.search(r"DESKTOP ready ticks=\d+ used=(\d+)KiB", g.log())
    if not used or int(used[1]) > 20480:
        raise AssertionError("Installed desktop exceeded its memory budget")
    g.key("ctrl", "b")
    g.wait("WEB frame=1", timeout=40)
    if "NETWORK ready_kib=" in g.log():
        raise AssertionError("A local page opened the network")
    g.key("ctrl", "l")
    g.type_text("www.iana.org" if live else "127.0.0.1")
    mark = len(g.log())
    g.key("ret")
    g.wait("NETWORK ready_kib=512", after=mark)
    g.wait("READER response=status", after=mark)
    if live:
        g.wait("READER response=page", after=mark, timeout=70)
        g.wait("WEB frame=1", after=mark, timeout=45)
        g.wait("NETWORK idle_kib=512", after=mark, timeout=90)
        time.sleep(0.4)
        g.capture("profile-browser-virtio" if g.controller == "virtio" else "profile-browser")
    else:
        g.wait("READER response=error", after=mark)
        if "NETWORK idle_kib=" in g.log()[mark:]:
            raise AssertionError("A rejected local address reserved transfer memory")
        mark = len(g.log())
        g.key("ctrl", "l")
        g.type_text("lumen://convert\n")
        g.wait("WEB frame=1", after=mark, timeout=40)

    g.key("ctrl", "t")
    g.wait("focus=Some(Terminal)")
    time.sleep(0.35)
    g.type_text("hello.exe\n")
    g.wait("APP exit=hello.exe code=0", timeout=20)
    mark = len(g.log())
    g.key("ctrl", "alt", "l")
    step(g, "Unlock", after=mark)
    log = g.log()[mark:]
    if "WEB closed" not in log or "remaining_kib=0" not in log:
        raise AssertionError("Browser or network state survived the profile lock")
    g.type_text(PASSPHRASE + "\n")
    g.wait("PROFILE unlocked", timeout=180, after=mark)
    if any(
        w in g.log()
        for w in (
            "WEB page stopped",
            "KERNEL PANIC",
            "APP fault=",
            "GPU timeout",
            "GPU stopped",
            PASSPHRASE,
        )
    ):
        raise AssertionError("The browser or another process failed")
    print(
        f"PASS  installed {g.controller}, 128 MiB, {used[1]} KiB desktop, web, native EXE and encrypted re-entry",
        flush=True,
    )

def check(live=False, virtio=False):
    machine = {"ram": 128, "native": "e1000"}
    if virtio:
        machine.update(native="virtio-net-pci", graphics="virtio", controller="virtio")
    with tempfile.TemporaryDirectory(dir=OUT) as work:
        target = Path(work) / "browser-pc.img"
        install(target, machine)
        with Guest(image=None, system=target, **machine) as g:
            try:
                exercise(g, live)
            except Exception:
                print(g.log()[-1600:], flush=True)
                if g.process.poll() is None:
                    g.capture("profile-browser-failure")
                raise

if __name__ == "__main__":
    parser = argparse.ArgumentParser(
        description="Run a 128 MiB installed desktop with an active browser, then lock it.\nThe optional live check visits only https://www.iana.org/ in the guest.\n"
    )
    parser.add_argument("--live", action="store_true")
    parser.add_argument(
        "--virtio", action="store_true", help="Use VirtIO graphics, disk and Ethernet"
    )
    args = parser.parse_args()
    check(args.live, args.virtio)
