from collections import Counter
from html import escape
import json
from pathlib import Path
import re

from .report_style import STYLE

LABELS = {
    "content": "Page drawn",
    "partial": "Partial page",
    "summary": "Page summary",
    "text": "Text view",
    "images": "Images only",
    "shapes": "CSS shapes only",
    "challenge": "Verification",
    "tls": "TLS failed",
    "timeout": "Timed out",
    "stopped": "Stopped",
    "empty": "No content",
    "loading": "Loading",
    "error": "Site error",
    "no_metrics": "No measurements",
    "no_frame": "No frame",
    "tracking": "Tracker blocked",
    "http": "Server refused",
    "mime": "Unsupported response",
    "redirect": "Redirect limit",
    "dns": "Address unavailable",
}
STAGES = {
    "automatic": "On open",
    "default": "Initial",
    "active": "Scripts",
    "external": "External files",
}
FILTERS = {
    "all": "All visits",
    "content": "Page drawn",
    "partial": "Partial",
    "other": "Other views",
    "unavailable": "Unavailable",
    "tested": "Input tests",
    "review": "Review notes",
}

RATINGS = {
    "R": "Readable",
    "L": "Layout issue",
    "S": "Little content",
    "T": "Text only",
    "B": "Unavailable",
    "E": "Stopped",
}

NAMES = {
    "notepadpp": "Notepad++",
    "xfce": "Xfce",
    "osm": "OSM",
    "openoffice": "OpenOffice",
    "winehq": "WineHQ",
    "reactos": "ReactOS",
    "g2g": "G2G",
    "7zip": "7-Zip",
    "obs": "OBS",
    "ffmpeg": "FFmpeg",
    "gimp": "GIMP",
    "cnil": "CNIL",
    "ratp": "RATP",
    "amd": "AMD",
    "nvidia": "NVIDIA",
    "sncf": "SNCF",
    "fnac": "Fnac",
    "lequipe": "L’Équipe",
    "webkit": "WebKit",
    "svg": "SVG",
    "gog": "GOG",
    "de": "DE",
    "tv": "TV",
    "js": "JS",
    "mdn": "MDN",
    "css": "CSS",
    "domparser": "DOMParser",
    "cnrs": "CNRS",
    "unesco": "UNESCO",
    "curl": "curl",
    "iana": "IANA",
    "tls": "TLS",
    "mit": "MIT",
    "w3c": "W3C",
    "gnu": "GNU",
    "github": "GitHub",
    "http": "HTTP",
    "npr": "NPR",
    "eff": "EFF",
    "fsf": "FSF",
    "llvm": "LLVM",
    "qemu": "QEMU",
    "openbsd": "OpenBSD",
    "freebsd": "FreeBSD",
    "wikimedia": "Wikimedia",
    "openstreetmap": "OpenStreetMap",
    "qt": "Qt",
    "youtube": "YouTube",
    "webassembly": "WebAssembly",
    "duckduckgo": "DuckDuckGo",
    "sqlite": "SQLite",
    "npm": "npm",
    "elitepvpers": "elitepvpers",
    "g2g": "G2G",
    "steamdb": "SteamDB",
    "pcgamingwiki": "PCGamingWiki",
    "jquery": "jQuery",
    "fr": "FR",
    "ja": "JA",
    "es": "ES",
    "stackoverflow": "Stack Overflow",
    "videolan": "VideoLAN",
    "kde": "KDE",
    "gnome": "GNOME",
    "lemonde": "Le Monde",
    "nasa": "NASA",
    "typescript": "TypeScript",
    "ikea": "IKEA",
    "arxiv": "arXiv",
    "libreoffice": "LibreOffice",
}

def group(state):
    if state in ("content", "partial"):
        return state
    if state in ("text", "images", "shapes", "summary"):
        return "other"
    return "unavailable"

def capture(name):
    if not re.fullmatch(r"survey-[a-z0-9-]+\.png", name):
        raise ValueError("Invalid capture filename")
    return name

def anchor(filename, label):
    return f'<a href="{capture(filename)}">{escape(label)}</a>'

def duration(ms):
    if ms is None:
        return "No timed content"
    return f"{ms / 1000:.2f} s to content" if ms >= 1000 else f"{int(ms)} ms to content"

def card(row, number, note, rating=None, desktop=False):
    name = row["name"]
    if not re.fullmatch("[a-z0-9-]+", name):
        raise ValueError("Invalid case name")
    stages = row["stages"]
    last = stages[-1]
    label = LABELS.get(last["state"], "Unavailable")
    cat = group(last["state"])
    tested = "input_changed_frame" in last
    assets = last.get("assets", {})
    path = capture(last.get("input_after", last["capture"]))
    metrics = [duration(last.get("content_ms"))]
    if last.get("worker_peak_kib"):
        metrics.append(f"{last['worker_peak_kib'] / 1024:.1f} MiB peak")
    for key, singular, plural in [
        ("css", "style sheet", "style sheets"),
        ("js", "script", "scripts"),
        ("modules", "module entry", "module entries"),
        ("rejected", "module error", "module errors"),
    ]:
        count = int(assets.get(key, 0))
        if count:
            metrics.append(f"{count} {singular if count == 1 else plural}")
    if last.get("scripts_stopped"):
        code = f" ({int(last['stop_code'])})" if last.get("stop_code") is not None else ""
        metrics.append(f"Scripts stopped{code} · Static retry")
    if last.get("trackers_blocked"):
        count = int(last["trackers_blocked"])
        metrics.append(f"{count} tracker request{'s' if count != 1 else ''} blocked")
    if last.get("resource_rejections"):
        count = int(last["resource_rejections"])
        metrics.append(f"{count} request{'s' if count != 1 else ''} failed")
    links = [anchor(s["capture"], STAGES[s["stage"]]) for s in stages]
    if "input_before" in last:
        links.extend(
            [
                anchor(last["input_before"], "Before input"),
                anchor(last["input_after"], "After input"),
            ]
        )
    flags = [cat]
    width, height = (1920, 1080) if desktop else (1280, 800)
    if desktop:
        flags.append("desktop")
    elif last.get("input_maximized"):
        flags.append("maximized")
    feedback = ""
    if tested:
        flags.append("tested")
        feedback = (
            '<div class="metrics">'
            + (
                "Visible change after input"
                if last["input_changed_frame"]
                else "No change confirmed"
            )
            + "</div>"
        )
        result = last.get("input_result")
        if result is not None:
            images = int(result.get("surface", {}).get("images", 0))
            fetches = int(result.get("resources", 0))
            if fetches or images:
                requests = "1 request" if fetches == 1 else f"{fetches} requests"
                paints = "1 raster draw" if images == 1 else f"{images} raster draws"
                feedback += (
                    f'<div class="metrics">After input &middot; {requests} &middot; {paints}</div>'
                )
    if rating:
        flags.append("rated-" + rating)
    if note or rating:
        flags.append("review")
        badge = f"<strong>{RATINGS[rating]}</strong> " if rating else ""
        feedback += f'<p class="note">{badge}{escape(note or "")}</p>'
    address = escape(row["address"])
    title = " ".join(NAMES.get(word, word.capitalize()) for word in name.split("-"))
    return f"""<article id="{name}" class="{" ".join(flags)}">
<a class="shot" href="{path}" aria-label="View full capture of {address}"><img width="{width}" height="{height}" loading="lazy" decoding="async" src="{path}" alt="{address} in Lumen"></a>
<div class="row"><h2>{number:02d} &nbsp;{title}</h2><span class="status">{label}</span></div>
<small class="address" title="{address}">{address}</small>
<div class="metrics">{" &middot; ".join(metrics)}</div>
{feedback}
<nav aria-label="Captures for {name}">{"".join(links)}</nav>
</article>"""

def render(report, notes=None, ratings=None):
    rows = report["pages"]
    notes = notes or {}
    ratings = ratings or {}
    cases = {row["name"] for row in rows}
    if set(ratings).difference(cases) or not all(rank in RATINGS for rank in ratings.values()):
        raise ValueError("Invalid visual rating or unknown case")
    counts = Counter(group(row["stages"][-1]["state"]) for row in rows)
    counts["all"] = len(rows)
    counts["tested"] = sum("input_changed_frame" in row["stages"][-1] for row in rows)
    counts["review"] = sum(bool(notes.get(row["name"])) for row in rows)
    options = FILTERS
    explanation = "Each label describes the last loading stage."
    if ratings:
        counts.update("rated-" + rank for rank in ratings.values())
        options = {
            "all": "All visits",
            **{"rated-" + rank: label for rank, label in RATINGS.items()},
            "tested": "Input tests",
        }
        explanation = "Filters use the visual review. The label next to each title is the browser’s own result."
    filters = []
    rules = []
    for key, label in options.items():
        if not counts[key]:
            continue
        checked = " checked" if key == "all" else ""
        filters.append(
            f'<label><input id="show-{key}" type="radio" name="view"{checked}>{label} <b>{counts[key]}</b></label>'
        )
        if not checked:
            rules.append(f"body:has(#show-{key}:checked) article:not(.{key}) {{display:none}}")
    content = "\n".join(
        card(r, i, notes.get(r["name"]), ratings.get(r["name"]), bool(report.get("desktop")))
        for i, r in enumerate(rows, 1)
    )
    date = escape(report["started"][:16].replace("T", " "))
    version = escape(report["image_sha256"])
    if report.get("browsing") == "automatic":
        explanation += " Each site opened from the address bar with automatic networking, eligible scripts and external files, and tracking protection."
    if report.get("desktop"):
        explanation += " The guest used a maximized browser at 1920×1080 in light mode."
    if report.get("language") == "fr-FR":
        explanation += " Lumen requested French. Sites may choose another language."
    if report.get("input_tests") is False:
        explanation += " This view skips scripted input checks."
    engine = escape(report["accel"].upper())
    return f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src 'self' file:; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">
<title>Lumen browser survey</title>
<style>{STYLE}
{" ".join(rules)}</style>
</head>
<body>
<header><strong><svg viewBox="0 0 32 32" aria-hidden="true"><path d="M9 10 30 2v5L9 15zM5 18l25-9v5L5 23zM2 26l15-6v5L2 31z"/></svg>Lumen</strong><time>{date} UTC &nbsp; · &nbsp; QEMU {engine} &nbsp; · &nbsp; {int(report["ram_mib"])} MiB</time></header>
<h1>Browser survey</h1>
<p>Open a screenshot to inspect the full desktop. {explanation}
“Page drawn” means Lumen displayed content. A page may still have missing styles, images or interactions.</p>
<div class="filters" role="radiogroup" aria-label="Filter visits">{"".join(filters)}</div>
<main>{content}</main>
<footer>Timings start at the last navigation or permission change. Peak memory covers the page process.
An input test compares the visible browser content before and after a key press or click. Changes can also come from page updates or the pointer itself.
<br>Image SHA-256 &nbsp; {version}</footer>
</body></html>
"""

def write(path: Path, notes=None, ratings=None):
    report = json.loads(path.read_text(encoding="utf-8"))
    target = path.with_suffix(".html")
    target.write_text(render(report, notes, ratings), encoding="utf-8")
    return target
