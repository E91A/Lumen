import tempfile
import time
from pathlib import Path

from paths import OUT
from samples import SAMPLES
from vm import Guest

def exercise(g):
    g.wait("DESKTOP ready", timeout=90)
    g.wait(f"CATALOG builtins={len(SAMPLES)} attached=3")
    g.wait(f"CATALOG linked={len(SAMPLES) + 2} unavailable=1")
    if "APP start=" in g.log() or "TEST samples=" in g.log():
        raise AssertionError("a program was started without user input")
    if "mouse=true wheel=true" not in g.log():
        raise AssertionError("missing PS/2 wheel support")
    x, y = 1153, 655

    def move(left, top):
        nonlocal x, y
        g.move(left - x, top - y)
        x, y = left, top
        time.sleep(0.18)

    def click(left, top, button="left"):
        move(left, top)
        g.click(button)
        time.sleep(0.28)

    def shot(name):
        time.sleep(0.42)
        g.capture(name)

    def focus(name):
        g.wait(f"focus=Some({name})", timeout=15)

    def filter_files(term):
        g.key("esc")
        g.key("ctrl", "f")
        g.type_text(term)
        time.sleep(0.3)

    g.key("ctrl", "e")
    focus("Files")
    click(287, 223, "right")
    shot("file-menu")
    g.key("spc")
    shot("note-preview")
    g.key("esc")
    click(380, 147)
    move(1153, 655)
    shot("pictures")
    click(228, 325)
    move(1153, 655)
    shot("picture-selection")
    if "PROFILE saved=" in g.log():
        raise AssertionError("a preview must not change the wallpaper")
    click(196, 146)
    click(345, 297, "wheel-down")
    shot("scroll")
    g.key("down")
    g.key("ret")
    g.wait("APP exit=primes.exe code=0", timeout=15)
    shot("calculation")
    g.key("alt", "f4")
    filter_files("win32-2")
    g.key("down")
    g.key("spc")
    shot("app-preview")
    mark = len(g.log())
    g.key("ret")
    shot("consent")
    if "APP start=win32-2.exe" in g.log()[mark:]:
        raise AssertionError("imported program launched before approval")
    g.key("tab")
    g.key("ret")
    g.wait("APP exit=win32-2.exe code=0", after=mark)
    shot("attached")
    g.key("alt", "f4")
    filter_files("broken")
    shot("files-filter")
    g.key("ret")
    shot("unsupported")
    g.key("ret")
    if "APP start=broken.exe" in g.log() or "APP rejected=broken.exe" in g.log():
        raise AssertionError("A known-incompatible program reached execution")
    focus("Files")
    filter_files("hello-2")
    g.key("ret")
    g.key("tab")
    g.key("ret")
    g.wait("APP exit=hello-2.exe code=0", timeout=15)
    time.sleep(0.5)
    click(1137, 756)
    focus("Security")
    g.wait("PROFILE encrypted=false", timeout=3)
    shot("security-imports")
    g.key("ctrl", "d")
    g.wait("focus=None workspace=1", timeout=15)
    g.key("ctrl", "spc")
    shot("search")
    print(
        "PASS  no auto-run, context menu, previews, wheel, x86/x64 import and recovery", flush=True
    )

def check():
    with tempfile.TemporaryDirectory(dir=OUT) as work:
        malformed = Path(work) / "broken.exe"
        malformed.write_bytes(b"not an executable")
        extras = [OUT / "apps/hello.exe", OUT / "apps/win32.exe", malformed]
        with Guest(apps=extras) as g:
            try:
                exercise(g)
            except Exception:
                if g.process.poll() is None:
                    g.capture("files-failure")
                print(g.log()[-1200:])
                raise

if __name__ == "__main__":
    check()
