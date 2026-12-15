from pathlib import Path
import tempfile
import time

from guard import image_digest
from optical import ISO
from paths import OUT
from vm import Guest
from volume_fixture import prepare
from volume_test import open_tools

def check(g):
    open_tools(g, 2)
    old_x, old_y = 1153, 655

    def click(x, y):
        nonlocal old_x, old_y
        g.move(x - old_x, y - old_y)
        old_x, old_y = x, y
        time.sleep(0.35)
        g.button(True)
        g.button(False)
        time.sleep(0.3)

    for name, suffix in (("COUNTER.EXE", ""), ("COUNT32.EXE", "-x86")):
        start = len(g.log())
        if suffix:
            g.key("down")
        g.key("ret")
        g.wait("FILES disk program compatible=", after=start)
        time.sleep(0.5)
        if "compatible=true" not in g.log()[start:]:
            raise AssertionError(f"Unresolved GUI imports in {name}")
        g.key("tab")
        g.key("ret")
        g.wait("APP start=" + name, after=start)
        g.wait("focus=Some(Program(", after=start)
        g.wait("APP state=Message", after=start)
        if "focus=Some(Terminal)" in g.log()[start:]:
            raise AssertionError("A GUI program should not need a console")
        time.sleep(0.5)
        click(573, 461)
        click(775, 461)
        click(565, 461)
        g.key("spc")
        time.sleep(0.6)
        g.capture("win32-window" + suffix)
        g.key("alt", "f4")
        g.wait("APP exit=" + name + " code=0", after=start)
        g.wait("focus=Some(Files)", after=start)
        print(
            f"PASS  {name} Windows C startup, window, text, buttons, keyboard and shutdown",
            flush=True,
        )

def run():
    OUT.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=OUT) as directory:
        disk = Path(directory) / "window.img"
        prepare(disk, gui=True)
        before = image_digest(disk)
        with Guest(image=ISO, system=disk, sound="off", ram=128) as guest:
            try:
                check(guest)
            except Exception:
                if guest.process.poll() is None:
                    guest.capture("window-failure")
                    print(guest.log()[-1200:])
                raise
        if image_digest(disk) != before:
            raise AssertionError("A Windows program modified its FAT32 drive")
        print("PASS  both Windows GUI apps read directly from an unchanged FAT32 drive")

if __name__ == "__main__":
    run()
