from pathlib import Path
import re
import tempfile
import time

from guard import image_digest
from optical import ISO
from paths import OUT
from tcc_fixture import CROSS, program
from vm import Guest
from volume_fixture import prepare
from volume_test import open_tools

def check(g, bits, *, shared=False):
    open_tools(g, 2 if shared else len(bits))
    for index, arch in enumerate(bits):
        name = "tcc.exe" if shared else CROSS[arch]
        label = f"library-{arch}" if shared else arch
        start = len(g.log())
        if index:
            g.key("down")
        g.key("ret")
        g.wait("FILES disk program compatible=", after=start)
        time.sleep(0.5)
        if "compatible=true" not in g.log()[start:]:
            raise AssertionError(f"Unresolved imports or unsupported image in {name}")
        if shared:
            g.capture(f"tinycc-approval-{arch}")

        output = approve(g, name, start, code=1)
        if output < 1500:
            raise AssertionError(f"Expected help text for {name}, saw {output} bytes")
        g.capture(f"tinycc-{label}")
        print(f"PASS  {name} Windows {arch}-bit via Files, {output} bytes of help", flush=True)
        for _ in range(4):
            g.key("pgup")
        time.sleep(0.45)
        g.capture(f"tinycc-help-{label}")
        for _ in range(4):
            g.key("pgdn")
        time.sleep(0.35)
        start = len(g.log())

        g.type_text("./" + name[0])
        g.key("tab")
        g.type_text(" -v\n")
        g.wait("FILES disk program compatible=true", after=start)
        output = approve(g, name, start)
        if not 8 <= output < 100:
            raise AssertionError(f"Expected a version line from {name}, saw {output} bytes")
        g.capture(f"tinycc-version-{label}")
        print(f"PASS  {name} -v from Terminal, {output} bytes of version information", flush=True)
        g.key("alt", "f4")
        g.wait("focus=Some(Files)", after=start)

def approve(g, name, start, code=0):
    g.key("tab")
    g.key("ret")
    deadline = time.monotonic() + 35
    while time.monotonic() < deadline:
        log = g.log()[start:]
        if any(f"APP {event}=" in log for event in ("exit", "fault", "unsupported")):
            break
        time.sleep(0.1)
    time.sleep(0.6)
    result = re.search(
        "APP exit=" + re.escape(name) + rf" code={code} .*?output=([0-9]+)", g.log()[start:]
    )
    if not result:
        raise AssertionError(f"{name} did not finish normally")
    return int(result.group(1))

def volume(bits, shared):
    if shared:
        files = [
            (b"TCC     EXE", "tcc.exe", program(bits[0])),
            (b"LIBTCC  DLL", "libtcc.dll", program(bits[0], library=True)),
        ]
    else:
        files = [
            (f"TCC{arch}   EXE".encode("ascii"), CROSS[arch], program(arch, cross=True))
            for arch in bits
        ]
    with tempfile.TemporaryDirectory(dir=OUT) as directory:
        disk = Path(directory) / "projects.img"
        prepare(disk, exfat=True, files=files)
        digest = image_digest(disk)
        with Guest(image=ISO, system=disk, sound="off") as guest:
            try:
                check(guest, bits, shared=shared)
            except Exception:
                if guest.process.poll() is None:
                    guest.capture("tinycc-failure")
                    print(guest.log()[-1200:])
                raise
        if image_digest(disk) != digest:
            raise AssertionError("The test volume changed")

def run(bits=("64", "32"), shared_only=False):
    if not shared_only:
        volume(bits, False)
    for arch in bits:
        volume([arch], True)

if __name__ == "__main__":
    import argparse

    parser = argparse.ArgumentParser(
        description="Run unmodified, independently published Windows programs inside Lumen."
    )
    parser.add_argument("--shared-only", action="store_true")
    parser.add_argument("--bits", choices=("32", "64"), nargs="+", default=("64", "32"))
    run(**vars(parser.parse_args()))
