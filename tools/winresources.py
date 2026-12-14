from pathlib import Path
import subprocess

from paths import ROOT

ICONS = {
    "hello",
    "primes",
    "greet",
    "about",
    "pocket",
    "clock",
    "win32",
    "sounds",
    "stopwatch",
    "counter",
}
TITLES = {"counter": "Counter", "stopwatch": "Stopwatch"}

def compile_resources(compiler, name: str, work: Path):
    if name not in ICONS:
        return []
    icon = ROOT / "assets/generated" / (name + ".ico")
    if not icon.is_file():
        raise FileNotFoundError("Run tools/assets.py to compile the sample icons.")
    script = work / "application.rc"
    obj = work / "application.res"
    lines = [f'101 ICON "{icon.as_posix()}"']
    if name in TITLES:
        lines.extend(["STRINGTABLE", "BEGIN", f'    201 "{TITLES[name]}"', "END"])
    script.write_text("\n".join(lines) + "\n", encoding="utf-8-sig")
    tool = compiler.sdk / "bin" / compiler.version / "x64/rc.exe"
    subprocess.run([tool, "/nologo", "/c65001", "/fo", obj, script], cwd=work, check=True)
    return [obj]
