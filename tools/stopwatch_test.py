import time

from PIL import Image

from optical import ISO
from paths import OUT
from vm import Guest

def read_clock(guest, name):
    time.sleep(0.55)
    guest.capture(name)
    with Image.open(OUT / (name + ".png")) as screen:
        if screen.size != (1280, 800):
            raise AssertionError("Unexpected test display size")
        return screen.crop((480, 309, 875, 360)).tobytes()

def check(g):
    g.wait("SETUP page=Welcome", timeout=140)
    g.key("down")
    g.key("ret")
    g.wait("DESKTOP ready", timeout=90)
    g.wait("ICONS embedded=9")
    g.key("ctrl", "spc")
    g.type_text("stopwatch")
    time.sleep(0.5)
    g.capture("find-stopwatch")
    g.key("ret")
    g.wait("APP start=stopwatch.exe")
    g.wait("focus=Some(Program(")
    g.wait("APP state=Message")
    if "focus=Some(Terminal)" in g.log():
        raise AssertionError("A graphical program opened Terminal")
    initial = read_clock(g, "stopwatch-ready")
    g.move(542 - 1153, 458 - 655)
    time.sleep(0.4)
    g.click()
    begun = read_clock(g, "stopwatch-start")
    running = read_clock(g, "stopwatch-running")
    if initial == begun or begun == running:
        raise AssertionError("WM_TIMER didn't advance the clock")
    g.key("s")
    time.sleep(0.45)
    g.key("spc")
    paused = read_clock(g, "stopwatch")
    if paused != read_clock(g, "stopwatch-pause"):
        raise AssertionError("Paused stopwatch kept running")
    g.key("spc")
    if paused == read_clock(g, "stopwatch-resume"):
        raise AssertionError("Stopwatch failed to resume")
    g.key("r")
    if initial != read_clock(g, "stopwatch-reset"):
        raise AssertionError("Reset failed to restore the initial value")
    g.key("alt", "f4")
    g.wait("APP exit=stopwatch.exe code=0")
    g.wait("DESKTOP focus=None")
    print("PASS  graphical PE32+ from search, timer, pause, split, resume, reset and close")

def run():
    with Guest(image=ISO, sound="off") as guest:
        try:
            check(guest)
        except Exception:
            if guest.process.poll() is None:
                guest.capture("stopwatch-failure")
                print(guest.log()[-1200:])
            raise

if __name__ == "__main__":
    run()
