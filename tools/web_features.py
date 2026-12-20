import subprocess
from dataclasses import dataclass
from pathlib import Path

WEB = Path(__file__).resolve().parents[1] / "crates/web-engine/web"

def source(names):
    return "\n".join((WEB / f"{name}.js").read_text(encoding="utf-8") for name in names)

@dataclass(frozen=True)
class Feature:
    scripts: tuple[str, ...]
    imports: str
    exports: str

    def source(self):
        return (
            f"'use strict';\n(({{ {self.imports} }}) => {{\n"
            f"{source(self.scripts)}\n"
            f"    return {{ {self.exports} }};\n}})"
        )

FEATURES = {
    "tracks": Feature(
        ("text_tracks",),
        "Event, EventTarget, HTMLMediaElement, HTMLTrackElement, later, liveCollection, noncopyable",
        "TextTrack, TextTrackList, TextTrackCueList, trackFor, tracksFor, trackState",
    ),
    "ports": Feature(
        ("message_ports",),
        "DOMException, EventTarget, MessageEvent, cloneData, later, noncopyable",
        "MessageChannel, MessagePort",
    ),
    "workers": Feature(
        ("workers",),
        "DOMException, Event, EventTarget, MessageEvent, TextDecoder, cloneData, later, "
        "objectURLs, noncopyable, page, timers, permitted, open, step, stop",
        "Worker",
    ),
    "drawing": Feature(
        ("canvas_pixels", "canvas"),
        "DOMException, color, dirty, submit",
        "ImageData, CanvasRenderingContext2D, context2D, resetCanvas, canvasPicture",
    ),
    "network": Feature(
        ("headers", "request", "response", "xhr"),
        "AbortController, AbortSignal, Blob, DOMException, Event, EventTarget, URL, attempt, "
        "blobData, clamp, freshResponses, later, objectURLs, page, parseJSON, resource, "
        "responseBlob, timers, now",
        "Headers, Request, Response, fetch: fetchResource, XMLHttpRequestEventTarget, "
        "XMLHttpRequest, ProgressEvent",
    ),
    "intl": Feature(
        ("locale", "numbers", "dates", "intl_text", "intl"),
        "arrayFrom, clamp, language",
        "api: intlNamespace(), NumberFormat, DateTimeFormat",
    ),
    "matrices": Feature(
        ("matrix", "transforms", "geometry_api"),
        "DOMException, unit, attempt, boxMetrics",
        "computedTransform, geometryInterfaces",
    ),
}

def compile_script(work, target, symbol, script, limit):
    bytecode = subprocess.check_output([target], input=script, cwd=work, timeout=30)
    if not 0 < len(bytecode) <= limit:
        raise ValueError(f"Invalid {symbol} length.")
    print(
        f"Browser {symbol}  {len(script):,} source bytes  {len(bytecode):,} compiled bytes",
        flush=True,
    )
    header = f"static const unsigned char {symbol}[] = {{\n"
    header += "\n".join(
        ",".join(map(str, bytecode[n : n + 48])) + "," for n in range(0, len(bytecode), 48)
    )
    return header + "\n};\n", len(bytecode)

def write_bootstrap(work, target, script):
    header, total = compile_script(work, target, "bootstrap", script, 512 * 1024)
    table = []
    for name, feature in FEATURES.items():
        symbol = f"feature_{name}"
        body, size = compile_script(work, target, symbol, feature.source().encode(), 96 * 1024)
        header += body
        total += size
        table.append(f'    {{"{name}", {symbol}, sizeof({symbol})}},')
    scope = (WEB.parent / "worker/scope.js").read_text(encoding="utf-8")
    script = f"'use strict';\n(port => {{\n{source(('encoding',))}\n{scope}\n}})"
    worker, size = compile_script(work, target, "worker_scope", script.encode(), 32 * 1024)
    (work / "worker_scope.h").write_text(worker, encoding="ascii")
    total += size
    if total > 512 * 1024:
        raise ValueError("Combined browser scripts exceed the build budget.")
    header += "static const PageFeature features[] = {\n" + "\n".join(table) + "\n};\n"
    (work / "bootstrap.h").write_text(header, encoding="ascii")
