import bz2
import hashlib
from pathlib import Path
import shutil
import subprocess
import urllib.request

from paths import TOOLS

ARCHIVES = {
    "vars.bz2": (
        "https://raw.githubusercontent.com/qemu/qemu/v11.1.0/pc-bios/edk2-i386-vars.fd.bz2",
        "83470f393b9a200838b2292a65ca5708a109005d65a6422f3fa23cb21c8179b9",
    ),
    "7zr.exe": (
        "https://github.com/ip7z/7zip/releases/download/26.06/7zr.exe",
        "e80db2dad715a6c5adabe292d31ed54e11f4e9b99ca349827b50573b175891bc",
    ),
    "7z2606-x64.exe": (
        "https://github.com/ip7z/7zip/releases/download/26.06/7z2606-x64.exe",
        "9b697f65ecc2d9b0152f5ee96d72dde522a7827690349d9307935dacf40f42ec",
    ),
    "qemu.exe": (
        "https://qemu.weilnetz.de/w64/qemu-w64-setup-20261213.exe",
        "ab1bfb3038718415ca20fe1243ed5af6cd5aabd9a20884af003a2398361ce57a"
        "238e05377b80a1b0e077886bb26d8dbd162f40b9bd582b0c3b0f2b8cbca73bee",
    ),
}

def verify(path: Path, expected: str) -> None:
    with path.open("rb") as f:
        actual = hashlib.file_digest(f, "sha512" if len(expected) == 128 else "sha256")
    if actual.hexdigest() != expected:
        raise ValueError(f"{path.name} failed integrity check. Refusing to extract it.")

def fetch() -> None:
    TOOLS.mkdir(exist_ok=True)
    for filename, (url, digest) in ARCHIVES.items():
        path = TOOLS / filename
        if not path.exists():
            print(f"Downloading {filename} from {url}", flush=True)
            partial = path.with_suffix(".partial")
            with urllib.request.urlopen(url, timeout=120) as source, partial.open("wb") as dest:
                shutil.copyfileobj(source, dest)
            verify(partial, digest)
            partial.replace(path)
        else:
            verify(path, digest)
    subprocess.run(
        [
            TOOLS / "7zr.exe",
            "x",
            "7z2606-x64.exe",
            "-o7zip",
            "-y",
            "7z.exe",
            "7z.dll",
            "License.txt",
        ],
        cwd=TOOLS,
        check=True,
    )
    subprocess.run(
        [
            TOOLS / "7zip/7z.exe",
            "x",
            "qemu.exe",
            "-oqemu",
            "-y",
            "qemu-system-x86_64.exe",
            "qemu-img.exe",
            "*.dll",
            "share/*",
            "lib/*",
            "etc/*",
            "COPYING*",
            "README*",
        ],
        cwd=TOOLS,
        check=True,
    )
    template = bz2.decompress((TOOLS / "vars.bz2").read_bytes())
    (TOOLS / "qemu/share/edk2-i386-vars.fd").write_bytes(template)
    subprocess.run([TOOLS / "qemu/qemu-system-x86_64.exe", "--version"], check=True)

if __name__ == "__main__":
    fetch()
