import json
import os
from pathlib import Path
import re

from paths import ROOT

def path_flags(target, extra=()):
    cargo = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")).resolve()
    flags = []
    for path, replacement in ((cargo, "/cargo"), (ROOT.resolve(), "/lumen")):
        for prefix in sorted({str(path), path.as_posix()}):
            flags.append(f"--remap-path-prefix={prefix}={replacement}")
    flags.extend(extra)
    return ["--config", f"target.{target}.rustflags={json.dumps(flags, ensure_ascii=False)}"]

def check_paths(data):
    for path in (ROOT.resolve(), Path.home()):
        for value in (str(path), path.as_posix()):
            for encoding in ("utf-8", "utf-16-le"):
                if value.encode(encoding) in data:
                    raise ValueError(
                        "A local build path remains in the binary. Check the Rust and C flags."
                    )
    if re.search(rb"(?i)[a-z]:[/\\]users[/\\]", data):
        raise ValueError("A Windows user directory remains in the binary.")
