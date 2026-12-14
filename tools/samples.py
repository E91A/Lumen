from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile

from guard import scan
from paths import OUT, ROOT
from runtime_sample import compile_standard
from winresources import compile_resources

SAMPLES = ("hello", "primes", "greet", "about", "pocket", "clock", "win32", "sounds", "stopwatch")
MAX_EXTRA = 6

@dataclass(frozen=True)
class WindowsTools:
    msvc: Path
    sdk: Path
    version: str

    @staticmethod
    def locate():
        program_files = Path(os.environ["ProgramFiles(x86)"])
        vswhere = program_files / "Microsoft Visual Studio/Installer/vswhere.exe"
        output = subprocess.check_output(
            [
                vswhere,
                "-latest",
                "-products",
                "*",
                "-requires",
                "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
                "-property",
                "installationPath",
            ],
            text=True,
        ).strip()
        if not output:
            raise RuntimeError("Visual Studio with x64 C++ tools is required.")
        vc = Path(output) / "VC"
        version = (vc / "Auxiliary/Build/Microsoft.VCToolsVersion.default.txt").read_text().strip()
        sdk = program_files / "Windows Kits/10"
        versions = [
            d.name
            for d in (sdk / "Include").iterdir()
            if (sdk / "Lib" / d.name / "um/x64/kernel32.lib").is_file()
        ]
        latest = max(versions, key=lambda v: tuple(map(int, v.split("."))))
        return WindowsTools(vc / "Tools/MSVC" / version, sdk, latest)

    def compile(self, name):
        source = ROOT / "samples" / f"{name}.c"

        with tempfile.TemporaryDirectory(dir=OUT) as directory:
            work = Path(directory)
            target = work / f"{name}.exe"
            if name == "stopwatch":
                target.write_bytes(compile_standard(self, gui=True, program=name))
            else:
                self._compile(name, source, target, work / f"{name}.obj")
            final = OUT / "apps" / target.name
            if (
                final.is_symlink()
                or not final.is_file()
                or final.read_bytes() != target.read_bytes()
            ):
                target.replace(final)
            return final

    def _compile(self, name, source, target, obj):
        arch = "x86" if name in {"win32", "disk32"} else "x64"
        toolchain = self.msvc / "bin/Hostx64" / arch
        includes = self.sdk / "Include" / self.version
        libraries = self.sdk / "Lib" / self.version / "um" / arch
        subsystem = "windows" if name == "about" else "console"
        subprocess.run(
            [
                toolchain / "cl.exe",
                "/nologo",
                "/W4",
                "/WX",
                "/O2",
                "/GS-",
                "/Zl",
                "/std:c17",
                "/utf-8",
                "/c",
                f"/I{self.msvc / 'include'}",
                *[f"/I{includes / p}" for p in ("ucrt", "shared", "um")],
                f"/Fo{obj}",
                source,
            ],
            cwd=ROOT,
            check=True,
        )
        subprocess.run(
            [
                toolchain / "link.exe",
                "/nologo",
                f"/machine:{arch}",
                "/nodefaultlib",
                "/entry:start",
                f"/subsystem:{subsystem}",
                "/nxcompat",
                "/dynamicbase",
                "/opt:ref",
                "/brepro",
                "/incremental:no",
                f"/out:{target}",
                obj,
                *compile_resources(self, name, obj.parent),
                libraries / "kernel32.lib",
                libraries / "user32.lib",
                libraries / "winmm.lib",
            ],
            cwd=ROOT,
            check=True,
        )

def bundle(extras=()):
    if len(extras) > MAX_EXTRA:
        raise ValueError(f"At most {MAX_EXTRA} extra applications are supported")
    (OUT / "apps").mkdir(parents=True, exist_ok=True)
    windows = WindowsTools.locate()
    samples = [windows.compile(name) for name in SAMPLES]
    entries = []
    names = set()
    for index, path in enumerate([*samples, *extras]):
        path = path.resolve(strict=True)
        name = path.name.lower()
        if not re.fullmatch(r"[a-z0-9][a-z0-9_-]{0,20}\.exe", name) or name in names:
            raise ValueError(f"Invalid or duplicate app name: {name}")
        if path.stat().st_size > 4 * 1024 * 1024:
            raise ValueError(f"{name} exceeds the 4 MiB limit")
        names.add(name)

        data = path.read_bytes()
        imported = index >= len(samples)
        file = name
        if imported:
            scan(data, name)
            file = name + ".bin"
            (OUT / "apps" / file).write_bytes(data)
        digest = list(hashlib.sha256(data).digest())
        builder = "imported" if imported else "bundled"
        entries.append(
            f'    App::{builder}({json.dumps(name)}, include_bytes!("apps/{file}"), {digest}),'
        )
    source = "&[\n" + "\n".join(entries) + "\n]\n"
    manifest = OUT / "bundle.rs"
    if not manifest.exists() or manifest.read_text() != source:
        manifest.write_text(source)
