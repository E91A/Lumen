import argparse
import os
from pathlib import Path
import struct
import subprocess

from paths import OUT, ROOT, TOOLS
from runtime_sample import compile_standard
from samples import WindowsTools

PROJECT = ROOT / "tools/ntfs/Fixture.csproj"
DLL = PROJECT.parent / "bin/Release/net8.0-windows/Fixture.dll"
ENV = dict(
    os.environ,
    DOTNET_CLI_HOME=str(TOOLS / "dotnet"),
    DOTNET_NOLOGO="1",
    DOTNET_CLI_TELEMETRY_OPTOUT="1",
    NUGET_PACKAGES=str(TOOLS / "nuget"),
)

def build(restore=False):
    if restore:
        subprocess.run(
            [
                "dotnet",
                "restore",
                PROJECT,
                "--locked-mode",
                "--source",
                "https://api.nuget.org/v3/index.json",
            ],
            env=ENV,
            check=True,
        )
    subprocess.run(
        ["dotnet", "build", PROJECT, "--configuration", "Release", "--no-restore"],
        env=ENV,
        check=True,
    )

def generate(path: Path):
    compiler = WindowsTools.locate()
    payload = bytearray()
    for arch in ("x64", "x86"):
        body = compile_standard(compiler, arch)
        payload.extend(struct.pack("<I", len(body)))
        payload.extend(body)
    with path.open("xb") as dest:
        subprocess.run(["dotnet", DLL], input=payload, stdout=dest, env=ENV, check=True)
    if path.stat().st_size != 128 * 1024 * 1024:
        raise AssertionError("Unexpected NTFS fixture length")

if __name__ == "__main__":
    parser = argparse.ArgumentParser(
        description="Generate a fresh NTFS filesystem in memory with DiscUtils for tests."
    )
    parser.add_argument("--restore", action="store_true", help="Fetch locked test dependencies")
    parser.add_argument(
        "--inspect", action="store_true", help="Keep a fixture file for reader development"
    )
    options = parser.parse_args()
    build(restore=options.restore)
    if options.inspect:
        generate(OUT / "ntfs-test.img")
