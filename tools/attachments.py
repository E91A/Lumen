from pathlib import Path
import re
import stat

from guard import scanned_blob
from samples import MAX_EXTRA, SAMPLES

MAX_BYTES = 4 * 1024 * 1024

def stage(paths, work: Path) -> list[tuple[str, Path]]:
    if len(paths) > MAX_EXTRA:
        raise ValueError(f"Choose up to {MAX_EXTRA} Windows executables per boot.")
    reserved = {f"{name}.exe" for name in SAMPLES}
    result = []
    for path in paths:
        path = Path(path)
        if (
            path.suffix.lower() != ".exe"
            or path.is_symlink()
            or not stat.S_ISREG(path.stat().st_mode)
        ):
            raise ValueError(f"Expected a regular .exe file. Check {path.name}.")
        with path.open("rb") as source:
            data = source.read(MAX_BYTES + 1)
        if not 0 < len(data) <= MAX_BYTES:
            raise ValueError(f"{path.name} must be a non-empty program up to 4 MiB.")

        stem = re.sub(r"[^a-z0-9._-]+", "-", path.stem.lower()).strip("._-")[:32] or "program"
        name = f"{stem}.exe"
        number = 2
        while name in reserved:
            name = f"{stem[:28]}-{number}.exe"
            number += 1
        reserved.add(name)
        dest = work / f"program-{len(result)}.bin"
        approved = scanned_blob(data, name)
        with dest.open("xb") as snapshot:
            snapshot.write(approved)
        result.append((name, dest))
    return result

def choose() -> list[Path]:
    try:
        from tkinter import Tk, filedialog
    except ImportError as error:
        raise RuntimeError(
            "The file picker requires Tk. Use python tools/launch.py --app FILE.exe instead."
        ) from error
    root = Tk()
    root.withdraw()
    try:
        selected = filedialog.askopenfilenames(
            parent=root,
            title="Open in Lumen  ·  Up to six Windows programs, 4 MiB each",
            filetypes=[("Windows programs", "*.exe")],
        )
        return [Path(p) for p in selected]
    finally:
        root.destroy()
