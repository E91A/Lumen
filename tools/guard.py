import ctypes
import hashlib
import os
from pathlib import Path
import struct
from ctypes import wintypes

class ScanError(RuntimeError):
    pass

def require_accepted(result: int) -> None:
    if result not in (0, 1):
        raise ScanError(f"Program blocked by antivirus policy (AMSI result {result}).")

def scan(data: bytes, name: str) -> None:
    if os.name != "nt":
        raise ScanError("Imported programs require Windows Antimalware Scan Interface (AMSI).")
    if not data or len(data) > 4 * 1024 * 1024:
        raise ScanError("Program size must be between 1 byte and 4 MiB.")

    try:
        amsi = ctypes.WinDLL("amsi.dll", winmode=0x800)
    except OSError as error:
        raise ScanError("AMSI is unavailable. Program import is disabled.") from error
    context = wintypes.HANDLE()
    session = wintypes.HANDLE()
    verdict = wintypes.DWORD(0xFFFFFFFF)
    amsi.AmsiInitialize.argtypes = [wintypes.LPCWSTR, ctypes.POINTER(wintypes.HANDLE)]
    amsi.AmsiInitialize.restype = ctypes.c_long
    amsi.AmsiUninitialize.argtypes = [wintypes.HANDLE]
    amsi.AmsiUninitialize.restype = None
    amsi.AmsiOpenSession.argtypes = [wintypes.HANDLE, ctypes.POINTER(wintypes.HANDLE)]
    amsi.AmsiOpenSession.restype = ctypes.c_long
    amsi.AmsiCloseSession.argtypes = [wintypes.HANDLE, wintypes.HANDLE]
    amsi.AmsiCloseSession.restype = None
    amsi.AmsiScanBuffer.argtypes = [
        wintypes.HANDLE,
        ctypes.c_void_p,
        wintypes.DWORD,
        wintypes.LPCWSTR,
        wintypes.HANDLE,
        ctypes.POINTER(wintypes.DWORD),
    ]
    amsi.AmsiScanBuffer.restype = ctypes.c_long

    def check(code, action):
        if code != 0:
            raise ScanError(
                f"Antivirus {action} failed (0x{code & 0xFFFFFFFF:08x}). Import blocked."
            )

    check(amsi.AmsiInitialize("LumenFileGuard/0.1", ctypes.byref(context)), "initialization")
    try:
        check(amsi.AmsiOpenSession(context, ctypes.byref(session)), "session")
        try:
            buffer = ctypes.create_string_buffer(data, len(data))
            check(
                amsi.AmsiScanBuffer(
                    context, buffer, len(data), name, session, ctypes.byref(verdict)
                ),
                "scan",
            )
            require_accepted(verdict.value)
        finally:
            amsi.AmsiCloseSession(context, session)
    finally:
        amsi.AmsiUninitialize(context)

def scanned_blob(data: bytes, name: str) -> bytes:
    scan(data, name)

    return struct.pack("<8s32s", b"LUMENAV1", hashlib.sha256(data).digest()) + data

def image_digest(path: Path) -> str:
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()

def verify_image(path: Path, snapshot: Path | None = None) -> None:
    manifest = path.with_suffix(".iso.sha256" if path.suffix == ".iso" else ".sha256")
    if not manifest.is_file() or manifest.read_text(encoding="ascii").strip() != image_digest(
        snapshot or path
    ):
        raise ValueError(f"{path.name} did not match its build checksum. Rebuild before booting.")
