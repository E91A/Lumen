import hashlib
import json
from pathlib import Path
import re
import subprocess

from paths import ROOT, TARGET
import web_engine

UPSTREAM = ROOT / "docs/upstream"
FALLBACKS = {
    "defmt-LICENSE-MIT.txt": "2710a622a896bba67356913d4d0492cab5465f61b2ecce6d880aeb483834fb50",
    "defmt-LICENSE-APACHE.txt": "8173d5c29b4f956d532781d2b86e4e30f83e6b7878dce18c919451d6ba707c90",
    "rlsf-LICENSE-MIT.txt": "55fe24d9720ee9b986d4255b32a0315d0caf0f8ec96201cb583da794872d45cd",
    "rlsf-LICENSE-APACHE.txt": "a60eea817514531668d7e00765731449fe14d059d3249e0bc93b36de45f759f2",
    "taffy-LICENSE.txt": "f97daf1a0124413dccf399a4e6626b4b74acd05282f80b6d64ac82225650b77a",
}
PREFIXES = ("license", "licence", "copyright", "notice", "copying")

def rust_packages():
    crates = {}
    for manifest, platform, opts in (
        ("Cargo.toml", TARGET, ["--features", "kernel"]),
        ("crates/web-engine/Cargo.toml", "x86_64-pc-windows-msvc", []),
    ):
        result = subprocess.check_output(
            [
                "cargo",
                "metadata",
                "--offline",
                "--locked",
                "--format-version",
                "1",
                "--filter-platform",
                platform,
                "--manifest-path",
                manifest,
                *opts,
            ],
            cwd=ROOT,
        )
        meta = json.loads(result)
        packages = {p["id"]: p for p in meta["packages"]}
        dependencies = {node["id"]: node["deps"] for node in meta["resolve"]["nodes"]}
        queue = [meta["resolve"]["root"]]
        seen = set()
        while queue:
            identity = queue.pop()
            if identity in seen:
                continue
            seen.add(identity)
            pkg = packages[identity]
            if pkg["source"]:
                crates[identity] = pkg
            if "proc-macro" in [kind for target in pkg["targets"] for kind in target["kind"]]:
                continue
            queue.extend(
                dep["pkg"]
                for dep in dependencies[identity]
                if any(k["kind"] is None for k in dep["dep_kinds"])
            )
    return sorted(crates.values(), key=lambda p: (p["name"], p["version"]))

def license_files(package):
    root = Path(package["manifest_path"]).parent
    found = sorted(p for p in root.iterdir() if p.is_file() and p.name.lower().startswith(PREFIXES))
    if not found and package["name"] == "zune-inflate" and package["version"] == "0.2.54":
        source = root / "src/lib.rs"
        notice = root.parent / "zune-core-0.5.4" / "LICENSE-MIT"
        if (
            "MIT" not in package["license"].split(" OR ")
            or hashlib.sha256(notice.read_bytes()).hexdigest()
            != "d30047bca3b516639339a3c279bb84c3483124fb5a9dafe3c75056a85090e745"
            or "Copyright (c) 2023." not in source.read_text(encoding="utf-8")[:150]
        ):
            raise ValueError("Check upstream zune-inflate notices")
        found.append(notice)
    if not found:
        for name, digest in FALLBACKS.items():
            if name.startswith(package["name"] + "-"):
                path = UPSTREAM / name
                if hashlib.sha256(path.read_bytes()).hexdigest() != digest:
                    raise ValueError(f"Incorrect upstream license file {name}")
                found.append(path)
    if not found:
        raise ValueError(f"No license files for {package['name']} {package['version']}")
    return found

def engine_notices():
    notices = []
    for source in web_engine.sources(fetch=False).values():
        for text in re.findall(r"(?s)/\*(.*?)\*/", source.decode("utf-8")):
            if re.search(
                r"(?i)copyright|permission is hereby|redistribution and use|licensed under|license, version",
                text,
            ):
                body = re.sub(r"(?m)^\s?\* ?", "", text).strip()
                if body not in notices:
                    notices.append(body)
    if not any("Fabrice Bellard" in n for n in notices) or not any(
        "Unicode, Inc." in n for n in notices
    ):
        raise ValueError("Check upstream engine notice layout")
    return notices

def render():
    docs = [
        "Lumen third-party notices",
        "QuickJS-NG " + web_engine.VERSION,
        "https://github.com/quickjs-ng/quickjs/releases/tag/v" + web_engine.VERSION,
        "Upstream amalgamation built with ECMAScript Atomics disabled for the Lumen page process.",
        *engine_notices(),
        "HTML character names and values from Python 3.13.0",
        "https://github.com/python/cpython/blob/v3.13.0/Lib/html/entities.py",
        "Copyright (c) 2001-2024 Python Software Foundation; All Rights Reserved",
        "The build sorts the HTML5 name table and converts its values to indexed UTF-8 bytes for the Lumen page process.",
        (UPSTREAM / "Python-3.13-LICENSE.txt").read_text(encoding="utf-8").strip(),
        "ESET Malware Indicators of Compromise, 2026-12-01",
        "https://github.com/eset/malware-ioc/tree/1889c1d8eecdf4cf2b4e936a380d5d8ceceda281",
        "The ESET sample SHA-256 lists were normalized, sorted, deduplicated and compiled into a local file index.",
        (ROOT / "assets/security/eset-BSD-2-Clause.txt").read_text(encoding="utf-8").strip(),
        "1Hosts (Lite) by badmojr, 2026-09-03",
        "https://github.com/badmojr/1Hosts/blob/7a4588e87bcf7e86e0b8169d391b8422bd3c5d36/Lite/domains.wildcards",
        "Credits and copyright https://badmojr.github.io/1Hosts/-data/lists/assets.txt",
        "The domain list in assets/privacy/1hosts-lite.txt is available under the Mozilla Public License, version 2.0. This source file omits the header, blank lines and 18 entries with underscores. A compressed index is compiled into Lumen. Report issues at https://github.com/badmojr/1Hosts/issues.",
        (ROOT / "assets/privacy/1hosts-MPL-2.0.txt").read_text(encoding="utf-8").strip(),
    ]
    for font in ("Inter", "JetBrainsMono", "Unifont"):
        docs.extend(
            [font, (ROOT / f"assets/fonts/{font}-OFL.txt").read_text(encoding="utf-8").strip()]
        )
    packages = rust_packages()
    for pkg in packages:
        docs.extend(
            [
                "=" * 72,
                f"{pkg['name']} {pkg['version']}  ({pkg['license']})",
                f"https://crates.io/crates/{pkg['name']}/{pkg['version']}",
            ]
        )
        if pkg["name"] == "zune-inflate":
            docs.append("Copyright (c) 2023. zune-image developers")
        for path in license_files(pkg):
            body = path.read_text(encoding="utf-8").strip()
            if not body:
                raise ValueError(f"Empty license file for {pkg['name']}")
            docs.extend([path.name, body])
    print(
        f"Collected license texts for {len(packages)} Cargo packages, QuickJS-NG, HTML character data, ESET file indicators, 1Hosts Lite and three fonts."
    )
    return "\n\n".join(docs).replace("\r\n", "\n") + "\n"

if __name__ == "__main__":
    (ROOT / "docs/NOTICES.txt").write_text(render(), encoding="utf-8", newline="\n")
