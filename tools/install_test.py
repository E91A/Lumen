import argparse
from pathlib import Path
import tempfile
import time

from guard import image_digest
from machine import create_disk, installed, pc, SIZE
from paths import INSTALLER, OUT
from samples import SAMPLES
from optical import ISO
from vm import CONTROLLERS, Guest

PASSPHRASE = "demo words for tests"
NOTE = "sealed from firmware tools"

def step(g, page, screenshot=None, *, after=0, timeout=90):
    if page == "Complete":
        start = time.monotonic()
        while "SETUP page=Complete" not in g.log()[after:]:
            log = g.log()[after:]
            if any(
                marker in log for marker in ("SETUP refused=", "SETUP page=Failure", "KERNEL PANIC")
            ):
                raise AssertionError(
                    "Setup failed before publishing the installation.\n" + log[-1400:]
                )
            if time.monotonic() - start > timeout:
                raise TimeoutError(log[-1000:])
            time.sleep(0.1)
    else:
        g.wait(f"SETUP page={page}", timeout=timeout, after=after)
    if screenshot:
        time.sleep(0.25)
        g.capture(screenshot)

def choose(g):
    step(g, "Welcome", "setup", timeout=150)
    g.key("ret")
    step(g, "Choose", "setup-drive")
    if "SETUP candidates=1" not in g.log():
        raise AssertionError(f"Wrong number of eligible drives.\n{g.log()[-1200:]}")
    g.key("ret")
    step(g, "Confirm", "setup-confirm")
    g.key("ret")
    if "SETUP checking" in g.log():
        raise AssertionError("Unconfirmed install started")
    g.type_text("install\n")

def shutdown(g):
    if g.process.wait(timeout=25) != 0 or "POWER shutdown" not in g.log():
        raise AssertionError("Guest did not shut down cleanly")

def check(controller="ide"):
    OUT.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=OUT) as work:
        target = Path(work) / "machine.img"
        create_disk(target)
        if installed(target):
            raise AssertionError("Blank media recognized as installed")
        with pc(target):
            try:
                with pc(target):
                    raise AssertionError("Two virtual PCs can open one disk")
            except OSError:
                pass
        media = ISO if controller in ("sata", "virtio") else INSTALLER
        machine = {"system": target, "controller": controller}
        if controller == "virtio":
            machine.update(ram=128, graphics="virtio", native="virtio-net-pci")
        with Guest(image=media, sound="off", **machine) as g:
            choose(g)
            step(g, "Complete", "setup-done", timeout=250)
            g.wait("verified=true")
            if controller == "virtio":
                g.wait("SETUP installed=VirtIO verified=true")
            g.key("down")
            g.key("ret")
            step(g, "Power")
            g.key("tab")
            g.key("ret")
            shutdown(g)
        if not installed(target):
            raise AssertionError("Installed disk failed independent verification")
        print(f"PASS  {controller} installation with verified GPT and boot files", flush=True)

        with Guest(image=None, **machine) as g:
            step(g, "Create", "create-profile", timeout=140)
            g.wait("UEFI mode=Installed verified=true")
            g.type_text(PASSPHRASE + "\n")
            step(g, "Repeat", "confirm-profile")
            g.type_text("the wrong words\n")
            if "PROFILE unlocked" in g.log():
                raise AssertionError("Profile created despite mismatched passphrases")
            g.type_text(PASSPHRASE + "\n")
            g.wait("DESKTOP ready", timeout=180)
            g.wait("PROFILE encrypted=true")
            if controller == "virtio":
                g.wait("GPU virtio 2D ready")
                g.wait("READER transport=Virtio Ethernet")
            g.wait("PROFILE writable=true generation=1")
            if PASSPHRASE in g.log():
                raise AssertionError("Passphrase written to console log")
            g.capture("installed")
            g.move(1137 - 1153, 756 - 655)
            g.click()
            g.wait("focus=Some(Security)", timeout=12)
            g.move(918 - 1137, 257 - 756)
            g.click()
            g.wait(f"GUARD verified={len(SAMPLES)} failed=0", timeout=15)
            g.move(203, 164)
            time.sleep(3)
            g.capture("security")
            g.key("ctrl", "n")
            g.type_text("private\n" + NOTE)
            mark = len(g.log())
            g.key("ctrl", "s")
            g.wait("PROFILE saved=", timeout=25, after=mark)
            mark = len(g.log())
            g.key("ctrl", "alt", "l")
            step(g, "Unlock", "lock", after=mark)
            g.type_text(PASSPHRASE + "\n")
            g.wait("PROFILE unlocked", timeout=180, after=mark)
            if PASSPHRASE in g.log() or NOTE in g.log():
                raise AssertionError("Private content written to the kernel log")

            g.move(38 - 1121, 756 - 421)
            g.click()
            g.key("ret")
            shutdown(g)

        with target.open("rb") as f:
            f.seek((2048 + 131072) * 512)
            storage = f.read(256 * 1024)
        if (
            not storage.startswith(b"LUMENV01")
            or PASSPHRASE.encode() in storage
            or NOTE.encode() in storage
        ):
            raise AssertionError("The profile was stored in an unexpected format")
        print(f"PASS  {controller} guest-owned encryption, lock and clean shutdown", flush=True)

        before = image_digest(target)
        with Guest(image=None, sound="off", **machine) as g:
            step(g, "Unlock", "unlock", timeout=130)
            g.type_text("incorrect password\n")
            g.wait("PROFILE unlock failed", timeout=180)
            if "DESKTOP ready" in g.log():
                raise AssertionError("Incorrect passphrase unlocked the desktop")
            g.capture("unlock-error")
            g.type_text(PASSPHRASE + "\n")
            g.wait("DESKTOP ready", timeout=180)
            g.wait("notes=3", timeout=3)
            g.key("ctrl", "spc")
            g.type_text("private\n")
            g.wait("focus=Some(Notes)", timeout=15)
        if image_digest(target) != before:
            raise AssertionError("Unlock and read-only search modified the disk")
        print(
            f"PASS  {controller} independent reboot, wrong key rejection and note recovery",
            flush=True,
        )

def refusal(controller="ide"):
    with tempfile.TemporaryDirectory(dir=OUT) as directory:
        disk = Path(directory) / "occupied.img"
        create_disk(disk)
        with disk.open("r+b") as f:
            f.seek(SIZE // 2 + 17)
            f.write(b"x")
        initial = image_digest(disk)
        media = INSTALLER if controller == "ide" else ISO
        with Guest(image=media, system=disk, controller=controller, sound="off") as g:
            choose(g)
            g.wait("SETUP refused=Occupied", timeout=200)
            step(g, "Failure", "setup-refused")
        if image_digest(disk) != initial:
            raise AssertionError("Nonempty disk changed")
        print(f"PASS  {controller} occupied target refused without changing any bytes")

if __name__ == "__main__":
    parser = argparse.ArgumentParser(
        description="Install the actual release on blank scratch media, boot it alone, create,\nlock and reopen an encrypted profile. No host key or import services are used.\n"
    )
    parser.add_argument("--controller", choices=CONTROLLERS, default="ide")
    args = parser.parse_args()
    check(args.controller)
    if args.controller == "ide":
        refusal()
