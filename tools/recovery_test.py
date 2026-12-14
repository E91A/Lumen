import hashlib
from pathlib import Path
import tempfile

from paths import OUT
from vm import Guest

SECTOR = 512
SLOT = 32768

def check():
    with tempfile.TemporaryDirectory(dir=OUT) as work:
        disk = Path(work) / "journal.data"
        with Guest(profile=disk) as guest:
            guest.wait("DESKTOP ready", timeout=90)
            for n in (1, 2):
                guest.key("ctrl", "n")
                guest.key("ctrl", "s")
                guest.wait(f"PROFILE saved={n}", timeout=12)
        data = bytearray(disk.read_bytes())

        data[SECTOR + SLOT + SECTOR] ^= 0x40
        disk.write_bytes(data)
        with Guest(profile=disk) as guest:
            guest.wait("DESKTOP ready", timeout=90)
            guest.wait("PROFILE writable=true generation=1 notes=3", timeout=2)
        data[SECTOR + SECTOR] ^= 0x40
        disk.write_bytes(data)
        expected = hashlib.sha256(data).digest()
        with Guest(profile=disk) as guest:
            guest.wait("DESKTOP ready", timeout=90)
            guest.wait("PROFILE writable=false", timeout=2)
            guest.key("ctrl", "n")
            guest.key("ctrl", "s")
            guest.wait("PROFILE save failed", timeout=8)
        if hashlib.sha256(disk.read_bytes()).digest() != expected:
            raise AssertionError("Lumen modified an unrecoverable profile")
        print("PASS  recovered last good generation and preserved a damaged test disk")

if __name__ == "__main__":
    check()
