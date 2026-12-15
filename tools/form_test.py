from pathlib import Path
import tempfile
import time

from PIL import Image, ImageChops

from guard import image_digest
from optical import ISO
from paths import OUT
from runtime_sample import compile_standard
from samples import WindowsTools
from vm import Guest
from volume_fixture import prepare
from volume_test import open_tools

def snapshot(g, name):
    time.sleep(0.35)
    g.capture(name)
    with Image.open(OUT / f"{name}.png") as image:
        return image.convert("RGB").crop((430, 250, 925, 537))

def changed(first, second, bounds):
    return ImageChops.difference(first.crop(bounds), second.crop(bounds)).getbbox() is not None

def check(g):
    open_tools(g, 2)
    old = (1153, 655)
    reference = None
    for name, suffix in (("FORM64.EXE", ""), ("FORM32.EXE", "-x86")):
        start = len(g.log())
        if suffix:
            g.key("down")
        g.key("ret")
        g.wait("FILES disk program compatible=true", after=start)
        time.sleep(0.4)
        g.key("tab")
        g.key("ret")
        g.wait(f"APP start={name}", after=start)
        g.wait("focus=Some(Program(", after=start)
        g.wait("APP state=Message", after=start)
        first = snapshot(g, "win32-form-initial" + suffix)
        g.type_text("12q809")
        g.key("tab")
        g.key("ctrl", "a")
        g.type_text("729")
        g.key("backspace")
        g.key("0")
        g.key("shift", "tab")
        g.key("ret")
        time.sleep(0.25)
        point = (876, 322)
        g.move(point[0] - old[0], point[1] - old[1])
        old = point
        time.sleep(0.3)
        g.button(True)
        g.button(False)
        time.sleep(0.2)
        g.key("shift", "left")
        g.key("shift", "left")
        selected = snapshot(g, "win32-form-selection" + suffix)
        g.type_text("70")
        g.key("left")
        g.key("backspace")
        g.key("8")
        g.key("tab")
        g.key("spc")
        g.key("shift", "tab")
        rest = (1153, 655)
        g.move(rest[0] - old[0], rest[1] - old[1])
        old = rest
        final = snapshot(g, "win32-form" + suffix)
        if not changed(first, final, (31, 54, 465, 99)) or not changed(
            first, final, (45, 120, 450, 167)
        ):
            raise AssertionError("The numbers and calculated total should both update")
        if not changed(selected, final, (250, 56, 460, 94)):
            raise AssertionError("The second edit control did not redraw")
        if reference is not None and ImageChops.difference(reference, final).getbbox():
            raise AssertionError("The two builds drew different controls")
        reference = final
        g.key("alt", "f4")
        g.wait(f"APP exit={name} code=", after=start)
        if f"APP exit={name} code=0" not in g.log()[start:]:
            raise AssertionError("The program rejected the selection, events or 1280 by 720 result")
        g.wait("focus=Some(Files)", after=start)
        print(
            f"PASS  {name} field selection, focus, numeric limits, pointer, swaps and 921,600 pixels",
            flush=True,
        )

def run():
    OUT.mkdir(exist_ok=True)
    compiler = WindowsTools.locate()
    files = [
        (name, None, compile_standard(compiler, arch, gui=True, program="form"))
        for name, arch in [(b"FORM64  EXE", "x64"), (b"FORM32  EXE", "x86")]
    ]
    with tempfile.TemporaryDirectory(dir=OUT) as directory:
        disk = Path(directory) / "form.img"
        prepare(disk, files=files)
        before = image_digest(disk)
        with Guest(image=ISO, system=disk, sound="off", ram=128) as guest:
            try:
                check(guest)
            except Exception:
                if guest.process.poll() is None:
                    guest.capture("form-failure")
                    print(guest.log()[-1200:])
                raise
        if before != image_digest(disk):
            raise AssertionError("The form changed the test drive")
        print("PASS  identical controls on x86 and x64 with an unchanged drive")

if __name__ == "__main__":
    run()
