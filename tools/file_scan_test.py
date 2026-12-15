from hashlib import sha256
from pathlib import Path
import tempfile
import time

from guard import image_digest
from optical import ISO
from paths import OUT
from vm import Guest
from samples import WindowsTools
from volume_fixture import prepare
from volume_test import open_tools

def check_file(guest, name, *keys):
    mark = len(guest.log())
    guest.key(*keys)
    guest.wait("GUARD file blocked=false", timeout=30, after=mark)
    time.sleep(0.4)
    guest.capture("scan-" + name)
    guest.key("ret")
    time.sleep(0.35)
    events = guest.log()[mark:]
    if any(
        entry in events
        for entry in (
            "APP start=",
            "FILES disk program",
            "FILES text ready",
            "WEB start",
            "KERNEL PANIC",
        )
    ):
        raise AssertionError("A scan opened the file or started an application")

def check():
    files = [
        (
            b"WEEKLY~1EXE",
            "Weekly totals.exe",
            WindowsTools.locate().compile("diskcalc").read_bytes(),
        ),
        (b"INFO    TXT", None, b"Private example for file checking.\n"),
        (b"GUIDE   HTM", None, b"<h1>Local page</h1><p>Document preview</p>"),
        (b"RECORDS BIN", None, bytes(range(256)) * 21),
    ]
    with tempfile.TemporaryDirectory(dir=OUT) as directory:
        disk = Path(directory) / "drive.img"
        prepare(disk, files=files)
        before = image_digest(disk)
        with Guest(image=ISO, system=disk, sound="off", controller="virtio", ram=128) as guest:
            open_tools(guest, len(files))
            guest.key("down")
            time.sleep(2.6)
            guest.capture("scan-selection")
            check_file(guest, "program", "ctrl", "i")
            guest.key("down")
            check_file(guest, "text", "ctrl", "i")
            guest.key("ret")
            guest.wait("FILES text ready", timeout=10)
            guest.key("esc")
            guest.key("down")
            check_file(guest, "html", "ctrl", "i")
            guest.key("down")
            check_file(guest, "binary", "ret")
            guest.key("home")
            guest.key("spc")
            guest.wait("FILES disk program compatible=true", timeout=20)
            log = guest.log()
            for _, _, data in files:
                if sha256(data).hexdigest() in log:
                    raise AssertionError("File digest in the log")
            if (
                "Private example" in log
                or "APP start=" in log
                or log.count("GUARD file blocked=false") != len(files)
            ):
                raise AssertionError("Unexpected action or file data in the log")
        if image_digest(disk) != before:
            raise AssertionError("A scan modified a disk")
        print(
            "PASS  local scan of EXE, text, HTML and binary without execution, logging contents or disk writes",
            flush=True,
        )

if __name__ == "__main__":
    check()
