import argparse
import hashlib
import io
from pathlib import Path
import subprocess
import tempfile
import urllib.request
import zipfile

from guard import scan
from paths import OUT, TOOLS
from samples import WindowsTools

RELEASE = "https://download.savannah.gnu.org/releases/tinycc/"
HASHES = {
    "64": "34a721949a2583fdff725312da092fa0f5f1f284b702e6f811c6954714faabb2",
    "32": "02e2bfe8c272a549b15e4bfa4507bd7e05304692af1761db6c1e8e88af675651",
}
MAX_ARCHIVE = 2 * 1024 * 1024

class SecureRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        if not newurl.startswith("https://"):
            raise ValueError("An HTTPS mirror is required")
        return super().redirect_request(req, fp, code, msg, headers, newurl)

CROSS = {"64": "i386-win32-tcc.exe", "32": "x86_64-win32-tcc.exe"}

def program(bits, *, fetch=False, cross=False, library=False):
    member = "libtcc.dll" if library else CROSS[bits] if cross else "tcc.exe"
    expected = HASHES[bits]
    name = f"tcc-0.9.27-win{bits}-bin.zip"
    path = TOOLS / name
    if not path.is_file() and fetch:
        opener = urllib.request.build_opener(SecureRedirect())
        with opener.open(RELEASE + name, timeout=30) as reply:
            body = reply.read(MAX_ARCHIVE + 1)
    else:
        with path.open("rb") as stream:
            body = stream.read(MAX_ARCHIVE + 1)
    if len(body) > MAX_ARCHIVE or hashlib.sha256(body).hexdigest() != expected:
        raise ValueError("Unexpected TinyCC archive digest")
    if not path.is_file() and fetch:
        TOOLS.mkdir(exist_ok=True)
        with path.open("xb") as target:
            target.write(body)
    with zipfile.ZipFile(io.BytesIO(body)) as archive:
        files = [item for item in archive.infolist() if item.filename.lower() == "tcc/" + member]
        if len(files) != 1 or not 1 <= files[0].file_size <= 1024 * 1024:
            raise ValueError("Unexpected TinyCC package layout")
        binary = archive.read(files[0])
    scan(binary, member)
    return binary

def inspect(binary: bytes):
    sdk = WindowsTools.locate()
    with tempfile.TemporaryDirectory(dir=OUT) as directory:
        path = Path(directory) / "image.bin"
        path.write_bytes(binary)
        subprocess.run(
            [sdk.msvc / "bin/Hostx64/x64/dumpbin.exe", "/nologo", "/imports", "/headers", path],
            cwd=directory,
            check=True,
        )

if __name__ == "__main__":
    parser = argparse.ArgumentParser(
        description="Independent compatibility check using the original TinyCC release.\nNever invoke the downloaded executable on the host. Read one ZIP member in\nmemory and verify the archive digest before providing a guest test file.\n"
    )
    parser.add_argument(
        "--fetch", action="store_true", help="Download and check the pinned releases"
    )
    parser.add_argument("--inspect", action="store_true", help="List PE headers and imported APIs")
    options = parser.parse_args()
    for arch in HASHES:
        for cross in (True, False):
            image = program(arch, fetch=options.fetch, cross=cross)
            name = CROSS[arch] if cross else "tcc.exe"
            print(
                f"{name}  {arch}-bit  {len(image)} bytes  SHA256 {hashlib.sha256(image).hexdigest()}",
                flush=True,
            )
            if options.inspect:
                inspect(image)
