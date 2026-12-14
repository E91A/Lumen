from contextlib import contextmanager
import ctypes
from ctypes import wintypes
import json
import os
from pathlib import Path
import stat
import subprocess

class TrustError(RuntimeError):
    pass

def local_file(path: Path) -> bool:
    if os.name != "nt" or not path.is_absolute() or len(path.drive) != 2 or ".." in path.parts:
        return False
    if any(":" in part for part in path.parts[1:]):
        return False
    kernel = ctypes.WinDLL("kernel32.dll", winmode=0x800)
    kernel.GetDriveTypeW.argtypes = [wintypes.LPCWSTR]
    kernel.GetDriveTypeW.restype = wintypes.UINT
    if kernel.GetDriveTypeW(path.anchor) != 3:
        return False
    try:
        for part in (*reversed(path.parents), path):
            info = part.lstat()
            if info.st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT:
                return False
        return stat.S_ISREG(info.st_mode)
    except OSError:
        return False

@contextmanager
def locked(path: Path):
    if not local_file(path):
        raise TrustError("Only a local installation in a standard folder is supported.")
    win = ctypes.WinDLL("kernel32.dll", winmode=0x800, use_last_error=True)
    win.CreateFileW.argtypes = [
        wintypes.LPCWSTR,
        wintypes.DWORD,
        wintypes.DWORD,
        ctypes.c_void_p,
        wintypes.DWORD,
        wintypes.DWORD,
        wintypes.HANDLE,
    ]
    win.CreateFileW.restype = wintypes.HANDLE
    win.CloseHandle.argtypes = [wintypes.HANDLE]
    win.CloseHandle.restype = wintypes.BOOL

    handle = win.CreateFileW(str(path), 0x80000000, 1, None, 3, 0x80, None)
    if handle in (None, ctypes.c_void_p(-1).value):
        raise TrustError("Cannot lock the client. Wait until it has finished updating.")
    try:
        if not local_file(path):
            raise TrustError("The client location changed during verification.")
        yield
    finally:
        win.CloseHandle(handle)

_SIGNATURE = r"""
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$p = $env:LUMEN_VERIFY_CLIENT
$s = Get-AuthenticodeSignature -LiteralPath $p
if ($s.Status -ne 'Valid' -or $null -eq $s.SignerCertificate) {exit 3}
$name = $s.SignerCertificate.GetNameInfo([Security.Cryptography.X509Certificates.X509NameType]::SimpleName, $false)
$original = (Get-Item -LiteralPath $p).VersionInfo.OriginalFilename
ConvertTo-Json -Compress -InputObject @{publisher=$name; original=$original}
"""

def identity(path: Path) -> dict:
    system = Path(os.environ["SystemRoot"]) / "System32"
    powershell = system / "WindowsPowerShell/v1.0/powershell.exe"
    try:
        result = subprocess.run(
            [powershell, "-NoProfile", "-NonInteractive", "-Command", _SIGNATURE],
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=30,
            cwd=system,
            creationflags=subprocess.CREATE_NO_WINDOW,
            env={**os.environ, "LUMEN_VERIFY_CLIENT": str(path)},
            check=True,
        )
        record = json.loads(result.stdout.decode("utf-8-sig"))
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        raise TrustError("Windows could not verify the launcher's digital signature.") from error
    if not isinstance(record, dict):
        raise TrustError("Windows returned an invalid signature report.")
    return record

def verify(path: Path, publisher: str, file: str):
    info = identity(path)
    original = info.get("original")
    if (
        info.get("publisher") != publisher
        or not isinstance(original, str)
        or original.lower() != file.lower()
    ):
        raise TrustError(
            "The signed publisher or original filename does not match the official client."
        )

def confirm(name, publisher, path) -> bool:
    user = ctypes.WinDLL("user32.dll", winmode=0x800)
    user.MessageBoxW.argtypes = [wintypes.HWND, wintypes.LPCWSTR, wintypes.LPCWSTR, wintypes.UINT]
    user.MessageBoxW.restype = ctypes.c_int
    message = (
        f"Open {name} on this Windows PC?\n\n"
        f"Verified publisher\n{publisher}\n\n{path}\n\n"
        "Lumen has shut down. Choose your game in the official client."
    )
    return user.MessageBoxW(None, message, "Lumen  ·  Return to Windows", 0x10124) == 6
