from pathlib import Path
import tempfile
import time

from guard import image_digest
from optical import ISO
from paths import OUT
from runtime_sample import compile_standard
from samples import WindowsTools
from vm import Guest
from volume_fixture import prepare
from volume_test import open_tools

PROGRAMS = ("thread", "stack")

def check(g, programs):
    open_tools(g, len(programs))
    for index, name in enumerate(programs):
        start = len(g.log())
        if index:
            g.key("down")
        g.key("ret")
        g.wait("FILES disk program compatible=", after=start)
        time.sleep(0.5)
        if "compatible=true" not in g.log()[start:]:
            raise AssertionError(f"Unresolved imports or unsupported image in {name}")
        g.key("tab")
        g.key("ret")
        g.wait("APP exit=" + name + " code=0", after=start, timeout=30)
        time.sleep(0.5)
        g.capture(name[:-4].lower())
        print(f"PASS  {name} via Files on exFAT", flush=True)
        g.key("alt", "f4")
        g.wait("focus=Some(Files)", after=start)

def run():
    compiler = WindowsTools.locate()
    files, names = [], []
    for program in PROGRAMS:
        for arch, suffix in (("x64", "64"), ("x86", "32")):
            stem = program.upper()[:6] + suffix
            names.append(stem + ".EXE")
            listing = (stem.ljust(8) + "EXE").encode("ascii")
            preferred = (
                {"thread": 0x10000000, "stack": 0x7F400000}.get(program) if arch == "x86" else None
            )
            binary = compile_standard(compiler, arch, program=program, image_base=preferred)
            if preferred is not None:
                offset = int.from_bytes(binary[60:64], "little") + 24 + 28
                if int.from_bytes(binary[offset : offset + 4], "little") != preferred:
                    raise AssertionError("The linker did not use the requested x86 image base")
            files.append((listing, None, binary))
    with tempfile.TemporaryDirectory(dir=OUT) as directory:
        disk = Path(directory) / "projects.img"
        prepare(disk, exfat=True, files=files)
        digest = image_digest(disk)
        with Guest(image=ISO, system=disk, sound="off", ram=128) as guest:
            try:
                check(guest, names)
            except Exception:
                if guest.process.poll() is None:
                    guest.capture("program-failure")
                    print(guest.log()[-1200:])
                raise
        if image_digest(disk) != digest:
            raise AssertionError("The test volume changed")

if __name__ == "__main__":
    run()
