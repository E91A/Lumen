from functools import cache, lru_cache
from urllib.parse import unquote_to_bytes

from paths import ROOT

DATA = ROOT / "assets/privacy"

@cache
def _domains():
    return b"\n" + (DATA / "1hosts-lite.txt").read_bytes() + (DATA / "services.txt").read_bytes()

@cache
def _rules(name):
    return frozenset((DATA / (name + ".txt")).read_bytes().splitlines())

@lru_cache(maxsize=256)
def blocked(host):
    data = _domains()
    name = host.lower().encode("ascii")
    while b"." in name:
        if b"\n" + name + b"\n" in data:
            return True
        name = name.partition(b".")[2]
    return False

def beacon(host, path):
    parts = []
    for part in unquote_to_bytes(path).lower().replace(b"\\", b"/").split(b"/"):
        if part == b"..":
            if parts:
                parts.pop()
        elif part not in (b"", b"."):
            parts.append(part)
    if not parts:
        return False
    if parts[-1] in _rules("endpoints"):
        return True
    route = b"/".join(parts)
    return route in {
        b"cdn-cgi/rum",
        b"cdn-cgi/rum.js",
        b"gtag/js",
        b"g/collect",
        b"analytics/collect",
        b"api/analytics/collect",
        b"api/telemetry",
    } or (route == b"tr" and (host == "facebook.com" or host.endswith(".facebook.com")))

def clean_query(query):
    if not query:
        return query
    params = _rules("parameters")
    return "&".join(
        field
        for field in query.split("&")
        if unquote_to_bytes(field.partition("=")[0]).lower() not in params
    )
