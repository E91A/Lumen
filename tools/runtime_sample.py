from pathlib import Path
import subprocess
import tempfile

from paths import OUT, ROOT
from winresources import compile_resources
from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from samples import WindowsTools

def compile_standard(
    compiler: "WindowsTools", arch="x64", inspect=False, gui=False, *, program=None, image_base=None
):
    program = program or ("counter" if gui else "standard")
    if program not in {
        "counter",
        "form",
        "standard",
        "stopwatch",
        "thread",
        "stack",
    } or arch not in {
        "x64",
        "x86",
    }:
        raise ValueError("Invalid sample name or architecture")
    libraries = ["user32.lib", "gdi32.lib", "/subsystem:windows"] if gui else []
    if image_base is not None:
        if arch != "x86" or not 0x10000 <= image_base < 0x80000000 or image_base % 0x10000:
            raise ValueError("Invalid x86 test image base")
        libraries.append(f"/base:0x{image_base:x}")
    includes = compiler.sdk / "Include" / compiler.version
    sdk = compiler.sdk / "Lib" / compiler.version
    tools = compiler.msvc / "bin/Hostx64" / arch
    with tempfile.TemporaryDirectory(dir=OUT) as directory:
        obj = Path(directory) / "standard.obj"
        path = obj.with_suffix(".exe")
        subprocess.run(
            [
                tools / "cl.exe",
                "/nologo",
                "/W4",
                "/WX",
                "/O2",
                "/MD",
                "/std:c17",
                f"/I{compiler.msvc / 'include'}",
                *[f"/I{includes / p}" for p in ("ucrt", "shared", "um")],
                f"/Fo{obj}",
                f"/Fe{path}",
                ROOT / "samples" / f"{program}.c",
                *compile_resources(compiler, program, obj.parent),
                "/link",
                f"/libpath:{compiler.msvc / 'lib' / arch}",
                f"/libpath:{sdk / 'um' / arch}",
                f"/libpath:{sdk / 'ucrt' / arch}",
                "/brepro",
                "/incremental:no",
                *libraries,
            ],
            cwd=ROOT,
            check=True,
        )
        if inspect:
            subprocess.run(
                [tools / "dumpbin.exe", "/nologo", "/imports", path], cwd=ROOT, check=True
            )
        return path.read_bytes()

if __name__ == "__main__":
    from samples import WindowsTools

    toolchain = WindowsTools.locate()
    for machine in ("x64", "x86"):
        print(machine, flush=True)
        print(len(compile_standard(toolchain, machine, inspect=True, gui=True)), flush=True)
