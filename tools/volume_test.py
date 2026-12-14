import argparse
from pathlib import Path
import tempfile
import time

from guard import image_digest
from optical import ISO
from paths import OUT
from vm import Guest
from volume_fixture import prepare

def open_tools(g, total):
    g.wait("SETUP page=Welcome", timeout=140)
    g.key("down")
    g.key("ret")
    g.wait("DESKTOP ready", timeout=90)
    g.wait("attached=0")
    g.key("ctrl", "e")
    g.wait("focus=Some(Files)")
    g.key("ctrl", "d")
    g.wait("FILES volumes=1")
    g.key("ret")
    g.wait("FILES directory entries=1")
    g.key("ret")
    g.wait(f"FILES directory entries={total}")

def check(g, filesystem):
    open_tools(g, 6)
    time.sleep(0.6)
    g.capture("drive-files")
    g.key("down")
    g.key("spc")
    g.wait("FILES disk program compatible=true")
    time.sleep(0.5)
    g.capture("drive-preview")
    g.key("esc")
    start = len(g.log())

    g.move(302 - 1153, 221 - 655)
    time.sleep(0.55)
    for _ in range(2):
        g.button(True)
        g.button(False)
    g.wait("FILES disk program compatible=true", after=start)
    time.sleep(0.6)
    g.capture("drive-confirm")
    g.key("ret")
    time.sleep(0.5)
    if "APP start=" in g.log():
        raise AssertionError("Preview or default confirmation ran the program")
    start = len(g.log())
    g.key("ret")
    g.wait("FILES disk program compatible=true", after=start)
    g.key("tab")
    g.key("ret")
    g.wait("APP exit=Weekly totals.exe code=0")
    time.sleep(0.45)
    g.capture("drive-run")
    print(f"PASS  PE32+ from a fragmented {filesystem} file with a long name", flush=True)

    def back():
        at = len(g.log())
        g.key("alt", "f4")
        g.wait("focus=Some(Files)", after=at)
        time.sleep(0.3)

    back()
    start = len(g.log())
    g.key("down")
    g.key("ret")
    g.wait("FILES disk program compatible=true", after=start)
    g.key("tab")
    g.key("ret")
    g.wait("APP exit=FIB.EXE code=0")
    time.sleep(0.6)
    g.capture("drive-run32")
    back()
    if "abi=X86" not in g.log() or "abi=X64" not in g.log():
        raise AssertionError("Expected both PE32 and PE32+")
    print("PASS  PE32 from a separate disk in native x86 compatibility mode", flush=True)
    g.key("down")
    g.key("ret")
    g.wait("FILES disk program compatible=false")
    time.sleep(0.5)
    g.capture("drive-missing")
    g.key("ret")
    g.key("down")
    g.key("ret")
    g.wait("FILES text ready")
    time.sleep(0.6)
    g.capture("drive-text")
    g.key("esc")
    for name in ("STDC64.EXE", "STDC32.EXE"):
        start = len(g.log())
        g.key("down")
        g.key("ret")
        g.wait("FILES disk program compatible=", after=start)
        if "compatible=true" not in g.log()[start:]:
            time.sleep(0.6)
            raise AssertionError(f"Unresolved imports in {name}")
        g.key("tab")
        g.key("ret")
        g.wait("APP exit=" + name + " code=0", after=start)
        time.sleep(0.5)
        g.capture("drive-" + name[:6].lower())
        print(f"PASS  MSVC /MD normal C startup, printf and heap in {name}", flush=True)
        back()
    g.key("backspace")
    g.wait("FILES up entries=1")
    if g.log().count("APP start=") != 4:
        raise AssertionError(g.log()[-1200:])
    print("PASS  missing imports refused, text viewed and parent folder restored", flush=True)

def run(usb=False, exfat=False):
    OUT.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=OUT) as directory:
        disk = Path(directory) / "projects.img"
        prepare(disk, exfat=exfat)
        before = image_digest(disk)
        transport = {"usb": "qemu-xhci", "usb_disk": disk} if usb else {"system": disk}
        with Guest(image=ISO, sound="off", **transport) as guest:
            try:
                check(guest, "exFAT" if exfat else "FAT32")
                if usb and (
                    "USB storage ready" not in guest.log() or "INPUT no PS/2" not in guest.log()
                ):
                    raise AssertionError("Expected exclusive USB input and storage")
            except Exception:
                if guest.process.poll() is None:
                    guest.capture("drive-failure")
                raise
        if image_digest(disk) != before:
            raise AssertionError("The test volume changed")
        print("PASS  unchanged disk, no host app channel, no app code on the host")

if __name__ == "__main__":
    parser = argparse.ArgumentParser(
        description="Boot the standalone ISO and open unmodified Windows files in Files.\nThe only path from the files to Lumen is an attached FAT32 or exFAT volume.\n"
    )
    parser.add_argument("--usb", action="store_true")
    parser.add_argument("--exfat", action="store_true")
    run(**vars(parser.parse_args()))
