import argparse
import hashlib
from pathlib import Path
import struct
import subprocess
import tempfile
import urllib.request
import zipfile

from paths import OUT, ROOT, TOOLS
from compiler import path_flags, check_paths
from samples import WindowsTools
from character_references import build_references
from script_text import share_sources
from script_modules import defer_module_links, reserve_module_flag
from script_policy import add_compilation_policy
from script_proxy import preserve_proxy_accessors
from script_storage import compact_properties
from web_features import source as web_source, write_bootstrap

ENGINE = ROOT / "crates/web-engine"
BUILD = ROOT / "target/page"
BINARY = OUT / "renderer.bin"
VERSION = "0.18.0"
ARCHIVE = TOOLS / f"quickjs-ng-{VERSION}.zip"
RELEASE = f"https://github.com/quickjs-ng/quickjs/releases/download/v{VERSION}/quickjs-amalgam.zip"
SHA256 = "6c05066a6b62b483e2ba0f83d7a16688c6958182b214bfd693529434cef84a9e"
SCRIPTS = (
    "start",
    "encoding",
    "data",
    "features",
    "formats",
    "policy",
    "events",
    "keyboard",
    "scheduler",
    "declarations",
    "dom",
    "pointer",
    "traversal",
    "character_data",
    "select",
    "dialogs",
    "collections",
    "media_tracks",
    "elements",
    "documents",
    "registry",
    "shadow",
    "popovers",
    "anchors",
    "geometry",
    "geometry_globals",
    "scroll",
    "observations",
    "intersection",
    "resize",
    "mutations",
    "queries",
    "relative_selectors",
    "selectors",
    "table",
    "grid",
    "html",
    "calc",
    "colors",
    "drawing",
    "custom",
    "values",
    "supports",
    "media",
    "containers",
    "responsive",
    "boxes",
    "nesting",
    "style_inventory",
    "style_cache",
    "style",
    "keyframes",
    "animations",
    "imports",
    "sheets",
    "component_styles",
    "url",
    "hyperlinks",
    "catalog",
    "requests",
    "blob",
    "image_objects",
    "network_api",
    "clone",
    "history",
    "language",
    "navigator",
    "performance_observer",
    "performance",
    "channels",
    "worker_api",
    "storage",
    "component_modules",
    "modules",
    "fallback_scripts",
    "scripts",
    "vector",
    "image_candidates",
    "thumbnails",
    "pictures",
    "gradient",
    "background",
    "forms",
    "picker",
    "picker_view",
    "editing",
    "activation",
    "summary",
    "rows",
    "runs",
    "style_tree",
    "layers",
    "paint",
    "computed",
    "loop",
)

class Redirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        if not newurl.startswith("https://"):
            raise ValueError("The source download requires HTTPS.")
        return super().redirect_request(req, fp, code, msg, headers, newurl)

def sources(fetch=False):
    if not ARCHIVE.exists() and fetch:
        TOOLS.mkdir(exist_ok=True)
        opener = urllib.request.build_opener(Redirect())
        with opener.open(RELEASE, timeout=60) as response:
            data = response.read(600001)
        if hashlib.sha256(data).hexdigest() != SHA256:
            raise ValueError("QuickJS-NG source digest does not match the release.")
        with ARCHIVE.open("xb") as file:
            file.write(data)
    if not ARCHIVE.is_file():
        raise FileNotFoundError("Run python tools/web_engine.py --fetch first.")
    with ARCHIVE.open("rb") as file:
        if hashlib.sha256(file.read(600001)).hexdigest() != SHA256:
            raise ValueError("Unexpected QuickJS-NG source digest.")
        with zipfile.ZipFile(file) as package:
            return {name: package.read(name) for name in ("quickjs.h", "quickjs-amalgam.c")}

def check_image(image):
    if image[:2] != b"MZ" or len(image) > 4 * 1024 * 1024:
        raise ValueError("Unexpected page processor size or format.")
    (header,) = struct.unpack_from("<I", image, 60)
    if image[header : header + 6] != b"PE\0\0\x64\x86":
        raise ValueError("The page processor must be x64.")
    optional = header + 24
    (size,) = struct.unpack_from("<I", image, optional + 56)
    if size > 4 * 1024 * 1024:
        raise ValueError("The page processor exceeds its address space.")
    sections = optional + struct.unpack_from("<H", image, header + 20)[0]
    _, rva, raw_size, file_offset = struct.unpack_from("<IIII", image, sections + 8)
    if (
        image[sections : sections + 8].rstrip(b"\0") != b".text"
        or rva != 4096
        or file_offset != rva
        or raw_size < 4096
        or file_offset + raw_size > len(image)
    ):
        raise ValueError("Renderer code is not aligned for immutable page sharing.")
    for directory in (1, 9, 13, 14):
        if any(struct.unpack_from("<II", image, optional + 112 + directory * 8)):
            raise ValueError(f"Forbidden image directory {directory} in the page processor.")

def compile_bootstrap(work, sdk, compiler, script):
    toolchain = sdk.msvc / "bin/Hostx64/x64"
    libs = sdk.sdk / "Lib" / sdk.version
    target = work / "compile-bootstrap.exe"
    src = ENGINE / "compiler/bootstrap.c"
    subprocess.run(
        [*compiler, "/W4", "/WX", "/O2", "/MT", src],
        cwd=work,
        check=True,
    )
    subprocess.run(
        [
            toolchain / "link.exe",
            "/nologo",
            "/machine:x64",
            "/subsystem:console",
            "/nxcompat",
            "/dynamicbase",
            "/opt:ref,icf",
            "/incremental:no",
            f"/out:{target}",
            f"/libpath:{sdk.msvc / 'lib/x64'}",
            f"/libpath:{libs / 'um/x64'}",
            f"/libpath:{libs / 'ucrt/x64'}",
            "quickjs-amalgam.obj",
            "bootstrap.obj",
            "libcmt.lib",
            "libucrt.lib",
            "libvcruntime.lib",
            "kernel32.lib",
        ],
        cwd=work,
        check=True,
    )
    write_bootstrap(work, target, script)

def interpreter_compiler(sdk, compiler):
    llvm = sdk.msvc.parent.parent / "Llvm"
    for path in (llvm / "x64/bin/clang-cl.exe", llvm / "bin/clang-cl.exe"):
        if path.is_file():
            return [
                path,
                "--target=x86_64-pc-windows-msvc",
                "/clang:-ffreestanding",
                f"/FI{ENGINE / 'port' / 'intrinsics.h'}",
                *[flag for flag in compiler[1:] if flag != "/experimental:c11atomics"],
                "/O2",
            ]
    return [*compiler, "/O2", "/wd4098"]

def build(*, fetch=False):
    source = sources(fetch)
    OUT.mkdir(exist_ok=True)
    subprocess.run(
        [
            "cargo",
            "build",
            *path_flags("x86_64-pc-windows-msvc"),
            "--release",
            "--manifest-path",
            ENGINE / "Cargo.toml",
            "--locked",
            "--offline",
            "--target-dir",
            BUILD,
        ],
        cwd=ROOT,
        check=True,
    )
    sdk = WindowsTools.locate()
    toolchain = sdk.msvc / "bin/Hostx64/x64"
    includes = sdk.sdk / "Include" / sdk.version
    port = ENGINE / "port"
    script = web_source(SCRIPTS).encode()
    with tempfile.TemporaryDirectory(dir=OUT) as directory:
        work = Path(directory)
        for name, body in source.items():
            body = reserve_module_flag(body)
            if name == "quickjs-amalgam.c":
                option = b"#define CONFIG_ATOMICS\n"
                if body.count(option) != 1:
                    raise ValueError("Check QuickJS atomic support after an engine update")
                body = share_sources(body.replace(option, b"\n"))
                body = add_compilation_policy(body)
                body = preserve_proxy_accessors(body)
                body = compact_properties(body)
                body = defer_module_links(body)
            (work / name).write_bytes(body)
        compiler = [
            toolchain / "cl.exe",
            "/nologo",
            "/utf-8",
            "/GS",
            "/Zl",
            "/c",
            "/std:c17",
            "/experimental:c11atomics",
            "/Gy",
            "/Gw",
            "/fp:precise",
            "/DNDEBUG",
            "/D_CRT_SECURE_NO_WARNINGS",
            f"/I{work}",
            f"/I{port}",
            f"/I{sdk.msvc / 'include'}",
            *[f"/I{includes / p}" for p in ("ucrt", "shared", "um")],
        ]
        interpreter = interpreter_compiler(sdk, compiler)
        print(f"JavaScript compiler  {interpreter[0].name}", flush=True)
        subprocess.run([*interpreter, "quickjs-amalgam.c"], cwd=work, check=True)
        compile_bootstrap(work, sdk, compiler, script)
        build_references(work)
        subprocess.run(
            compiler
            + [
                "/W4",
                "/WX",
                "/O2",
                port / "main.c",
                port / "format.c",
                port / "platform.c",
                port / "modules.c",
                port / "workers.c",
                port / "worker_messages.c",
                port / "dynamic.c",
                port / "characters.c",
            ],
            cwd=work,
            check=True,
        )
        subprocess.run(
            compiler + ["/W4", "/WX", "/O2", "/Oi-", port / "memory.c"], cwd=work, check=True
        )
        subprocess.run(
            [toolchain / "ml64.exe", "/nologo", "/c", port / "gates.asm"], cwd=work, check=True
        )
        target = work / BINARY.name
        subprocess.run(
            [
                toolchain / "link.exe",
                "/nologo",
                "/machine:x64",
                "/nodefaultlib",
                "/entry:web_start",
                "/subsystem:windows",
                "/nxcompat",
                "/dynamicbase",
                "/opt:ref,icf",
                "/filealign:4096",
                "/brepro",
                "/incremental:no",
                f"/out:{target}",
                "/map:renderer.map",
                "quickjs-amalgam.obj",
                "main.obj",
                "modules.obj",
                "workers.obj",
                "worker_messages.obj",
                "dynamic.obj",
                "characters.obj",
                "platform.obj",
                "memory.obj",
                "format.obj",
                "gates.obj",
                BUILD / "release/lumen_web_engine.lib",
            ],
            cwd=work,
            check=True,
        )
        data = target.read_bytes()
        check_image(data)
        check_paths(data)
        target.replace(BINARY)
        (work / "renderer.map").replace(OUT / "renderer.map")
        print(
            f"Native web process  {len(data):,} bytes  SHA256 {hashlib.sha256(data).hexdigest()}",
            flush=True,
        )

if __name__ == "__main__":
    parser = argparse.ArgumentParser(
        description="Build the freestanding page processor. Never execute it on the build PC."
    )
    parser.add_argument(
        "--fetch", action="store_true", help="Download and verify the source package if missing"
    )
    build(**vars(parser.parse_args()))
