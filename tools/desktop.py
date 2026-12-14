import os
from pathlib import Path
import sys

from paths import INSTALLER, ROOT
from guard import verify_image
from vm import QEMU

NAME = "Lumen - QEMU.cmd"

def quoted(path):
    value = str(path.resolve(strict=True))
    if any(ch in value for ch in ('"', "\r", "\n")):
        raise ValueError("Invalid path for a Windows command file.")
    return '"' + value.replace("%", "%%") + '"'

def command():
    text = f"""@echo off
setlocal EnableExtensions DisableDelayedExpansion
title Lumen - QEMU
pushd {quoted(ROOT)} || goto missing
set "check="
if /I "%~1"=="--check" set "check=--check"
echo Starting Lumen in its own virtual PC...
echo Click the QEMU window to use it. Ctrl+Alt+G releases the mouse.
echo Press F2 in Setup for a French keyboard.
echo The virtual disk is out\\Lumen-PC.img. Your physical drives are not attached.
{quoted(Path(sys.executable))} -B "tools\\launch.py" --native-network e1000 %check%
set "result=%errorlevel%"
popd
if not "%result%"=="0" goto failed
exit /b 0

:missing
echo The Lumen project folder has moved. Recreate this shortcut from the project.
:failed
if /I not "%~1"=="--check" pause
exit /b 1
"""
    return text.replace("\n", "\r\n").encode("mbcs")

def install():
    if os.name != "nt":
        raise RuntimeError("The optional desktop command file requires Windows.")
    if not (QEMU / "qemu-system-x86_64.exe").is_file():
        raise FileNotFoundError("Run python tools/setup.py first.")
    verify_image(INSTALLER)

    from ctypes import WinDLL, create_unicode_buffer, wintypes, c_void_p, c_int, c_long

    query = WinDLL("shell32.dll", winmode=0x800).SHGetFolderPathW
    query.argtypes = [c_void_p, c_int, c_void_p, wintypes.DWORD, wintypes.LPWSTR]
    query.restype = c_long
    folder = create_unicode_buffer(260)
    if query(None, 0x10, None, 0, folder) != 0 or not folder.value:
        raise OSError("Could not locate the Windows desktop.")
    target = Path(folder.value) / NAME
    data = command()
    try:
        with target.open("xb") as file:
            file.write(data)
    except FileExistsError:
        if target.is_symlink() or target.read_bytes() != data:
            raise FileExistsError(f"Existing file left unchanged at {target}") from None
    if target.read_bytes() != data:
        raise OSError("The desktop command file could not be verified.")
    print(target)

if __name__ == "__main__":
    install()
