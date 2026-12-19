from hashlib import sha256
import json
import os
from pathlib import Path
import stat

from guard import image_digest
from paths import INSTALLER, OUT, ROOT
from optical import ISO

STAMP = OUT / "release.json"
TOP_LEVEL = (
    "Cargo.lock",
    "Cargo.toml",
    ".cargo/config.toml",
    ".gitattributes",
    ".gitignore",
    "Open apps in Lumen.cmd",
    "Start Lumen.cmd",
    "Start with Windows tools.cmd",
)
SOURCE_FOLDERS = {
    "src": {".rs", ".S", ".txt"},
    "samples": {".c", ".h"},
    "tests": {".rs"},
    "crates": {".rs", ".c", ".h", ".asm", ".S", ".js", ".lock", ".toml"},
    "tools": {".rs", ".py", ".cs", ".csproj", ".lock", ".toml"},
    "assets": {".rs", ".svg", ".ttf", ".txt", ".png", ".html"},
}
EXCLUDE = {"bin", "obj", "target", "generated", "__pycache__", "build", ".git", ".tools"}

def regular(path: Path):
    info = path.lstat()
    path.resolve(strict=True).relative_to(ROOT.resolve())
    if (
        not stat.S_ISREG(info.st_mode)
        or info.st_nlink != 1
        or getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
    ):
        raise ValueError(f"Expected a single project file at {path}")
    return path

def sources():
    files = [regular(ROOT / name) for name in TOP_LEVEL]
    for folder, suffixes in SOURCE_FOLDERS.items():
        for directory, children, names in os.walk(ROOT / folder, followlinks=False):
            children[:] = [n for n in children if n not in EXCLUDE and not n.startswith(".")]
            directory = Path(directory)
            if directory.is_symlink() or directory.is_junction():
                raise ValueError("Unexpected linked directory in source tree")
            for name in names:
                if Path(name).suffix in suffixes or name in {
                    "packages.lock.json",
                    "unifont-17.0.05.hex.gz",
                }:
                    files.append(regular(directory / name))
    return sorted(files, key=lambda p: p.relative_to(ROOT).as_posix())

def source_digest():
    digest = sha256()
    for path in sources():
        digest.update(path.relative_to(ROOT).as_posix().encode("utf-8") + b"\0")
        digest.update(bytes.fromhex(image_digest(path)))
    return digest.hexdigest()

def stamp(before):
    if source_digest() != before:
        raise RuntimeError("Source changed during the release build. Rebuild before packaging.")
    data = {
        "source_sha256": before,
        "iso_sha256": image_digest(ISO),
        "image_sha256": image_digest(INSTALLER),
    }
    STAMP.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
