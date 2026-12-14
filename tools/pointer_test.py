from pathlib import Path
import tempfile
import time
import re

from paths import CHECKS, OUT
from vm import Guest

def run():
    with tempfile.TemporaryDirectory(dir=OUT) as work:
        profile = Path(work) / "pointing.data"
        with Guest(image=CHECKS, profile=profile) as g:
            g.wait("DESKTOP ready", timeout=90)
            try:
                exercise(g)
            except Exception:
                if g.process.poll() is None:
                    g.capture("pointer-failure")
                raise
        with Guest(image=CHECKS, profile=profile) as g:
            g.wait("DESKTOP ready", timeout=90)
            if "wall=2 dark=false" not in g.log():
                raise AssertionError("preferences did not survive reboot")
            g.capture("ember")
            print("PASS  pointer, workspaces, profile recovery", flush=True)

def exercise(g):
    x, y = 1153, 655

    def move(left, top):
        nonlocal x, y
        g.move(left - x, top - y)
        x, y = left, top
        time.sleep(0.20)

    def click(left, top):
        move(left, top)
        g.click()
        time.sleep(0.28)

    def wait(marker, after=0):
        g.wait(marker, timeout=12, after=after)

    g.wait("PERF seconds=4 ", timeout=20)
    rows = [
        tuple(map(int, row))
        for row in re.findall(
            r"PERF seconds=(\d+) frames=(\d+) pixels=(\d+) cursor=(\d+) idle=(\d+)", g.log()
        )
        if int(row[1]) > 0
    ]
    print(f"Idle measurements {rows[-3:]}", flush=True)
    if len(rows) < 2:
        raise AssertionError("insufficient idle samples")
    if rows[-1][2] - rows[0][2] > 52000 or rows[-1][4] <= rows[0][4]:
        raise AssertionError("unexpected redraws or lack of idle waits")
    click(38, 230)
    wait("focus=Some(Files)")
    move(1153, 655)
    g.capture("files")
    click(458, 146)
    g.capture("programs")
    marker = len(g.log())
    click(958, 220)
    wait("APP exit=hello.exe code=0", marker)
    marker = len(g.log())
    click(1020, 211)
    wait("focus=Some(Files)", marker)
    move(328, 94)
    g.button(True)
    move(434, 139)
    g.button(False)
    time.sleep(0.45)
    g.capture("dragged")
    click(213, 758)
    wait("workspace=3")
    click(38, 638)
    wait("focus=Some(Settings)")
    click(880, 308)
    click(863, 445)
    time.sleep(1.6)
    g.capture("preferences")
    wait("PROFILE saved=")
    click(38, 570)
    wait("focus=Some(Activity)")
    time.sleep(0.4)
    g.capture("activity")
    click(125, 758)
    time.sleep(0.5)
    g.capture("workspace")

if __name__ == "__main__":
    run()
