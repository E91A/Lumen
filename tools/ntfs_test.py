from pathlib import Path
import tempfile
import time

from guard import image_digest
from ntfs_fixture import build, generate
from optical import ISO
from paths import OUT
from vm import Guest
from volume_test import open_tools

def check(g):
    open_tools(g, 73)
    time.sleep(0.6)
    g.capture("ntfs-files")
    for name in ("ALPHA.EXE", "BRAVO.EXE"):
        start = len(g.log())
        g.key("ret")
        g.wait("FILES disk program compatible=true", after=start)
        g.key("tab")
        g.key("ret")
        g.wait("APP exit=" + name + " code=0", after=start, timeout=30)
        time.sleep(0.5)
        g.capture("ntfs-" + name[:5].lower())
        print(f"PASS  {name} via Files on NTFS", flush=True)
        g.key("alt", "f4")
        g.wait("focus=Some(Files)", after=start)
        g.key("down")
    g.key("ret")
    g.wait("FILES text ready")
    time.sleep(0.5)
    g.capture("ntfs-text")
    if g.log().count("APP start=") != 2:
        raise AssertionError("Unexpected execution count")
    print("PASS  multi-node directory, hidden file filtering and resident UTF-8 text", flush=True)

def run():
    build()
    with tempfile.TemporaryDirectory(dir=OUT) as directory:
        disk = Path(directory) / "ntfs.img"
        generate(disk)
        digest = image_digest(disk)
        with Guest(image=ISO, system=disk, sound="off") as guest:
            try:
                check(guest)
            except Exception:
                if guest.process.poll() is None:
                    guest.capture("ntfs-failure")
                    print(guest.log()[-1200:])
                raise
        if image_digest(disk) != digest:
            raise AssertionError("The test NTFS volume changed")
        print("PASS  NTFS disk unchanged")

if __name__ == "__main__":
    run()
