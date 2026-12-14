import re
import tempfile
import time
from pathlib import Path

from paths import OUT
from vm import Guest

def interact(machine):
    machine.wait("DESKTOP ready", timeout=90)
    print(machine.log()[-560:], flush=True)
    time.sleep(0.3)
    machine.capture("desktop")
    machine.key("ctrl", "t")
    machine.wait("focus=Some(Terminal)")
    marker = len(machine.log())
    machine.type_text("hello.exe\n")
    machine.wait("APP exit=hello.exe code=0", after=marker)
    time.sleep(0.5)
    machine.capture("terminal")
    marker = len(machine.log())
    machine.type_text("greet\n")
    machine.wait("APP state=Input", after=marker)
    machine.type_text("ada\n")
    machine.wait("APP exit=greet.exe code=0", after=marker)
    time.sleep(0.3)
    machine.capture("greet")
    marker = len(machine.log())
    machine.type_text("about\n")
    machine.wait("APP state=Dialog", after=marker)
    time.sleep(0.4)
    machine.capture("dialog")
    machine.key("ret")
    machine.wait("APP exit=about.exe code=0", after=marker)
    machine.key("ctrl", "n")
    machine.wait("focus=Some(Notes)")
    machine.key("ret")
    machine.type_text("lumen persists")
    marker = len(machine.log())
    machine.key("ctrl", "s")
    machine.wait("PROFILE saved=", after=marker)
    time.sleep(0.4)
    machine.capture("notes")
    machine.key("ctrl", "spc")
    machine.type_text("calc")
    time.sleep(0.4)
    machine.capture("find")
    machine.key("ret")
    machine.wait("focus=Some(Calculator)")
    machine.key("7")
    machine.key("shift", "8")
    machine.key("6")
    machine.key("ret")
    time.sleep(0.4)
    machine.capture("calculator")
    machine.key("f1")
    machine.wait("focus=Some(Settings)")
    time.sleep(0.4)
    machine.capture("settings")
    print(machine.log()[-1250:], flush=True)

def check():
    with tempfile.TemporaryDirectory(dir=OUT) as work:
        profile = Path(work) / "integration.data"
        with Guest(profile=profile) as g:
            try:
                interact(g)
            except Exception:
                if g.process.poll() is None:
                    g.capture("failure")
                raise
        if b"lumen persists" not in profile.read_bytes():
            raise AssertionError("saved text is absent from the profile disk")
        with Guest(profile=profile) as g:
            g.wait("DESKTOP ready", timeout=90)
            if not re.search(r"PROFILE writable=true generation=[1-9]\d* notes=3", g.log()):
                raise AssertionError("profile failed to restore")
            print("PASS  interactive applications and restart", flush=True)

if __name__ == "__main__":
    check()
