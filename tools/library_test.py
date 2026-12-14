from pathlib import Path
import tempfile
import time

from guard import image_digest
from install_test import PASSPHRASE, choose, shutdown, step
from machine import create_disk, installed
from optical import ISO
from paths import OUT
from vm import Guest
from volume_fixture import prepare

DATA = (2048 + 131072) * 512
PROGRAM = DATA + 2 * (32 * 1024 + 512)

def capture(g, name):
    time.sleep(0.65)
    g.capture(name)

def power(g):
    g.move(38 - 1153, 756 - 655)
    time.sleep(0.4)
    g.click()
    g.key("ret")
    shutdown(g)

def setup_and_store(g):
    choose(g)
    step(g, "Complete", timeout=300)
    g.key("ret")
    step(g, "Create", timeout=150)
    g.type_text(PASSPHRASE + "\n")
    step(g, "Repeat")
    g.type_text(PASSPHRASE + "\n")
    g.wait("DESKTOP ready", timeout=210)
    g.wait("PROFILE encrypted=true")
    g.wait("USB storage ready")
    g.key("ctrl", "e")
    g.wait("focus=Some(Files)")
    g.key("ctrl", "d")
    g.wait("FILES volumes=1")
    g.key("ret")
    g.wait("FILES directory entries=1")
    g.key("ret")
    g.wait("FILES directory entries=2")
    g.key("ret")
    g.wait("FILES disk program compatible=true")
    capture(g, "save-program")
    g.key("ctrl", "s")
    g.wait("LIBRARY updated saved=1", timeout=75)
    if "APP start=" in g.log():
        raise AssertionError("Saving an executable started it")
    capture(g, "saved-programs")
    power(g)

def unlock(g):
    step(g, "Unlock", timeout=160)
    g.type_text(PASSPHRASE + "\n")
    g.wait("DESKTOP ready", timeout=220)
    if "USB storage ready" in g.log() or "APP start=" in g.log() or PASSPHRASE in g.log():
        raise AssertionError("Unexpected media, automatic execution or credential exposure")

def reopen(g):
    unlock(g)
    g.key("ctrl", "spc")
    g.type_text("counter\n")
    g.wait("LIBRARY inspected=0 compatible=true", timeout=60)
    capture(g, "saved-confirm")
    g.key("ret")
    time.sleep(0.55)
    if "APP start=" in g.log():
        raise AssertionError("Default action must stay Cancel for a saved program")
    g.key("ctrl", "spc")
    mark = len(g.log())
    g.type_text("counter\n")
    g.wait("LIBRARY inspected=0 compatible=true", after=mark)
    g.key("tab")
    g.key("ret")
    g.wait("APP start=COUNTER.EXE")
    g.wait("focus=Some(Program(")
    g.key("spc")
    g.key("spc")
    capture(g, "saved-window")
    g.key("alt", "f4")
    g.wait("APP exit=COUNTER.EXE code=0")
    g.wait("focus=None")
    power(g)

def tampered(g):
    unlock(g)
    g.key("ctrl", "e")
    g.wait("focus=Some(Files)")
    g.key("ctrl", "f")
    g.type_text("counter")
    g.key("down")
    g.key("ret")
    g.wait("LIBRARY read failed")
    capture(g, "saved-corrupt")
    g.key("delete")
    capture(g, "remove-program")
    g.key("ret")
    if "LIBRARY updated" in g.log() or "APP start=" in g.log():
        raise AssertionError("Corruption caused program execution or unconfirmed removal")
    g.key("delete")
    g.key("tab")
    g.key("ret")
    g.wait("LIBRARY updated saved=0", timeout=60)
    power(g)

def run():
    OUT.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=OUT) as directory:
        disk = Path(directory) / "blank.img"
        stick = Path(directory) / "stick.img"
        create_disk(disk)
        prepare(stick, gui=True)
        before = image_digest(stick)
        for stage, options in [
            (setup_and_store, dict(image=ISO, usb="qemu-xhci", usb_disk=stick)),
            (reopen, dict(image=None)),
            (tampered, dict(image=None)),
        ]:
            with Guest(system=disk, sound="off", **options) as g:
                try:
                    stage(g)
                except Exception:
                    if g.process.poll() is None:
                        g.capture("library-failure")
                    print(g.log()[-1350:])
                    raise
            if stage is setup_and_store:
                if image_digest(stick) != before or not installed(disk):
                    raise AssertionError("Installation or removable drive protection failed")
                with disk.open("rb") as source:
                    source.seek(DATA)
                    region = source.read(1024 * 1024)
                if (
                    b"COUNTER.EXE" in region
                    or PASSPHRASE.encode() in region
                    or region[PROGRAM - DATA : PROGRAM - DATA + 2] == b"MZ"
                    or not any(region[PROGRAM - DATA :])
                ):
                    raise AssertionError("The saved executable appears absent or unencrypted")
                print(
                    "PASS  USB installation input, encrypted save without execution, unchanged USB",
                    flush=True,
                )
            if stage is reopen:
                print(
                    "PASS  independent boot, no external media, search, consent and Win32 execution",
                    flush=True,
                )

                with disk.open("r+b") as synthetic:
                    synthetic.seek(PROGRAM + 707)
                    byte = synthetic.read(1)[0]
                    synthetic.seek(PROGRAM + 707)
                    synthetic.write(bytes([byte ^ 1]))
            if stage is tampered:
                print("PASS  damaged copy refused, cancel and confirm deletion")

if __name__ == "__main__":
    run()
