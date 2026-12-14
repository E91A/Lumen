from pathlib import Path
import tempfile
import time

from optical import ISO
from paths import OUT
from vm import Guest
from volume_fixture import prepare
from volume_test import open_tools

def search(g, term):
    g.key("ctrl", "spc")
    g.type_text(term)
    g.key("ret")

def check(g):
    open_tools(g, 2)
    g.wait("KERNEL process slots=3")
    for slot, name in enumerate(("COUNTER.EXE", "COUNT32.EXE")):
        start = len(g.log())
        if slot:
            g.key("ctrl", "e")
            g.wait("focus=Some(Files)", after=start)
            g.key("down")
        g.key("ret")
        g.wait("FILES disk program compatible=true", after=start)
        g.key("tab")
        g.key("ret")
        g.wait(f"APP start={name} id={slot + 1}", after=start)
        g.wait(f"focus=Some(Program(Slot({slot})))", after=start)
        g.wait("APP state=Message", after=start)
        for _ in range(slot + 1):
            g.key("spc")
    g.capture("two-counter-windows")
    search(g, "greet.exe")
    g.wait("APP start=greet.exe id=3")
    g.wait("APP state=Input")
    search(g, "activity")
    g.wait("focus=Some(Activity)")
    time.sleep(0.65)
    g.capture("three-processes")
    search(g, "stopwatch")
    time.sleep(0.55)
    if g.log().count("APP start=") != 3:
        raise AssertionError("An active process slot was reused")
    g.capture("process-limit")
    start = len(g.log())
    g.key("ctrl", "t")
    g.wait("focus=Some(Terminal)", after=start)
    g.type_text("ari\n")
    g.wait("APP exit=greet.exe code=0")
    print(
        "PASS  two GUI processes and one interactive console, no live-slot replacement", flush=True
    )

    start = len(g.log())
    search(g, "stopwatch")
    g.wait("APP start=stopwatch.exe id=4", after=start)
    g.wait("focus=Some(Program(Slot(2)))", after=start)
    g.key("spc")
    time.sleep(0.6)
    g.capture("three-windows")

    g.move(325 - 1153, 758 - 655)
    time.sleep(0.5)
    for slot, name in enumerate(("COUNTER.EXE", "COUNT32.EXE")):
        start = len(g.log())
        g.button(True)
        g.button(False)
        g.wait(f"focus=Some(Program(Slot({slot})))", after=start)
        if slot == 0:
            g.key("spc")
        g.key("alt", "f4")
        g.wait(f"APP exit={name} code=0", after=start)
        g.wait("focus=Some(Program(Slot(2)))", after=start)
        time.sleep(0.35)
    g.key("alt", "f4")
    g.wait("APP exit=stopwatch.exe code=0")
    if "APP fault=" in g.log() or g.log().count("APP exit=") != 4:
        raise AssertionError("Unexpected application fault or exit")
    print(
        "PASS  slot reuse, per-window input, independent state, timers, close and focus", flush=True
    )

def run():
    with tempfile.TemporaryDirectory(dir=OUT) as directory:
        disk = Path(directory) / "projects.img"
        prepare(disk, gui=True)
        with Guest(image=ISO, system=disk, sound="off") as g:
            try:
                check(g)
            except Exception:
                if g.process.poll() is None:
                    g.capture("multitask-failure")
                    print(g.log()[-1600:])
                raise

if __name__ == "__main__":
    run()
