from contextlib import contextmanager
import hashlib
import os
from pathlib import Path
import stat

from paths import OUT

SYSTEM_DISK = OUT / "Lumen-PC.img"
SIZE = 128 * 1024 * 1024
LAB_TAG = b"LUMEN-VIRTUAL-PROFILE-01"
LAB_SIZE = 1024 * 1024

CONFIG_OFFSET = (2048 + 32 + 2 * 1024 + 3) * 512

def check_file(path: Path, size: int):
    path.resolve().relative_to(OUT.resolve())
    info = path.lstat()
    if (
        not stat.S_ISREG(info.st_mode)
        or info.st_size != size
        or info.st_nlink != 1
        or getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
    ):
        raise ValueError(f"{path.name} must be a regular, unlinked project disk.")

def create_disk(path: Path):
    path.parent.resolve().relative_to(OUT.resolve())
    with path.open("xb") as f:
        f.truncate(SIZE)

def initialize_lab(path: Path):
    path.parent.resolve().relative_to(OUT.resolve())
    with path.open("xb") as f:
        f.write(LAB_TAG)
        f.truncate(LAB_SIZE)

def validate_lab(path: Path):
    check_file(path, LAB_SIZE)
    with path.open("rb") as f:
        if f.read(len(LAB_TAG)) != LAB_TAG:
            raise ValueError("Invalid disposable test disk.")

def boot_info(record: bytes, kind: int) -> tuple[int, bytes] | None:
    if len(record) != 512 or record[8] != kind or not any(record[12:28]):
        return None
    if record[:8] == b"LUMENC02":
        if (
            any(record[9:12])
            or any(record[96:])
            or record[64:96] != hashlib.sha256(record[:64]).digest()
        ):
            return None
    elif record[:8] == b"LUMENC03":
        if (
            record[11] != 0
            or any(record[88:96])
            or any(record[128:])
            or record[96:128] != hashlib.sha256(record[:96]).digest()
        ):
            return None
    else:
        return None
    size = int.from_bytes(record[28:32], "little")
    if 512 <= size <= 48 * 1024 * 1024:
        return size, record[32:64]
    return None

def build_matches(installer: Path, disk: Path) -> bool:
    def read(path, kind):
        with path.open("rb") as source:
            source.seek(CONFIG_OFFSET)
            return boot_info(source.read(512), kind)

    current = read(installer, 1)
    return current is not None and current == read(disk, 2)

def installed(path: Path) -> bool:
    check_file(path, SIZE)
    with path.open("rb") as f:
        f.seek(CONFIG_OFFSET)
        info = boot_info(f.read(512), 2)
        if info is not None:
            count, digest = info
            checksum = hashlib.sha256()
            while count:
                block = f.read(min(count, 256 * 1024))
                if not block:
                    raise ValueError("Incomplete installed kernel.")
                checksum.update(block)
                count -= len(block)
            if checksum.digest() == digest:
                return True
            raise ValueError(
                "The installed kernel checksum is incorrect. The disk was left unchanged."
            )
        f.seek(0)
        empty = bytes(1024 * 1024)
        for _ in range(SIZE // len(empty)):
            if f.read(len(empty)) != empty:
                raise ValueError(
                    "The PC disk contains data but has no valid installation. No reset performed."
                )
    return False

@contextmanager
def pc(path=SYSTEM_DISK):
    OUT.mkdir(exist_ok=True)
    if not path.exists():
        create_disk(path)
    check_file(path, SIZE)
    with path.open("r+b") as lock:
        lock.seek(SIZE + 4096)
        try:
            if os.name == "nt":
                import msvcrt

                msvcrt.locking(lock.fileno(), msvcrt.LK_NBLCK, 1)
            else:
                import fcntl

                fcntl.lockf(lock, fcntl.LOCK_EX | fcntl.LOCK_NB, 1, SIZE + 4096)
        except OSError as error:
            raise OSError("This Lumen PC is already running.") from error
        yield installed(path)
