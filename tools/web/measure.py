import re
from collections import Counter
import time

from PIL import Image, ImageChops

def changed_pixels(before, after):
    bounds = (237, 178, 1109, 631)
    with Image.open(before) as a, Image.open(after) as b:
        if a.size != b.size or a.width < bounds[2] or a.height < bounds[3]:
            raise ValueError("Unexpected guest display dimensions")
        diff = ImageChops.difference(a.crop(bounds).convert("RGB"), b.crop(bounds).convert("RGB"))
    r, g, b = diff.split()
    strongest = ImageChops.lighter(r, ImageChops.lighter(g, b))
    return sum(strongest.histogram()[1:])

def last(pattern, text, default=None):
    results = re.findall(pattern, text)
    return results[-1] if results else default

def fields(line):
    return {k: int(v) for k, v in re.findall(r"([a-z]+)=(\d+)", line)}

def describe(events):
    _, marker, current = events.rpartition("WEB scripts stopped")
    visual = last(r"WEB surface=([a-z]+)(.*)", current)
    failure = last(r"WEB response_failure=([a-z]+)", events)
    counts = fields(last(r"WEB assets (.+)", current, ""))
    permissions = last(
        r"WEB permissions script=(true|false) external=(true|false)", events, ("false", "false")
    )
    if "WEB page stopped" in events:
        state = "stopped"
    elif "READER response=error" in events:
        state = failure or "error"
    elif visual:
        state = visual[0]
    elif "WEB frame=" in current:
        state = "no_metrics"
    elif "WEB start" in current:
        state = "no_frame"
    elif "READER response=page" in events:
        state = "text"
    else:
        state = "timeout"
    surface = fields(visual[1]) if visual else {}
    if state in ("content", "shapes"):
        if surface.get("partial"):
            state = "partial"
        elif not (surface.get("text") or surface.get("fields")) and surface.get("images"):
            state = "images"
    code = last(r"WEB engine stopped code=(\d+)", events)
    if code is None:
        code = last(r"WEB scripts stopped reason=Engine\((\d+)\)", events)
    slots = re.findall(r"NETWORK resource [^\r\n]*\bslot=(\d+)", events)
    sizes = re.findall(r"(?:worker|heap)_kib=(\d+)", events)
    return dict(
        state=state,
        scripts_allowed=permissions[0] == "true",
        scripts_stopped=bool(marker),
        external_allowed=permissions[1] == "true",
        trackers_blocked=int(last(r"WEB trackers blocked=(\d+)", events, "0")),
        stop_code=None if code is None else int(code),
        resource_failures=dict(Counter(re.findall(r"WEB request failure=([a-z-]+)", events))),
        surface=surface,
        assets=counts,
        frames=len(re.findall(r"WEB frame=\d+", events)),
        resource_rejections=events.count("WEB subresource=false"),
        resources=events.count("WEB subresource="),
        worker_peak_kib=max(map(int, sizes), default=0),
        simultaneous_requests=max(map(int, slots), default=-1) + 1,
    )

def observe(guest, mark, start, timeout=70):
    first = None
    content = None
    changed = start
    quiet = 5.0 if guest.accel == "tcg" else 1.6
    count = 0
    while True:
        events = guest.log()[mark:]
        if "KERNEL PANIC" in events or "KERNEL FAULT" in events:
            raise RuntimeError("Kernel stopped during a web visit")
        now = time.monotonic()
        if first is None and (
            "WEB frame=" in events
            or "READER response=error" in events
            or ("READER response=page" in events and "WEB start" not in events)
        ):
            first = now
        if content is None and re.search(
            r"WEB surface=(?:shapes\b|content [^\n]*?(?:text|fields|images)=[1-9])", events
        ):
            content = now
        if "WEB page stopped" in events or "READER response=error" in events:
            break
        updates = (
            events.count("WEB subresource=")
            + events.count("NETWORK resource")
            + events.count("WEB frame=")
            + events.count("WEB assets")
            + events.count("WEB heap_kib=")
            + events.count("WEB scripts stopped")
            + events.count("WEB worker=")
        )
        if updates != count:
            changed = now
            count = updates
        _, marker, current = events.rpartition("WEB scripts stopped")
        busy = current.rfind("WEB worker=busy") > current.rfind("WEB worker=idle")
        pending = (
            busy
            or (("WEB start" in current or marker) and "WEB assets " not in current)
            or current.count("NETWORK resource") > current.count("WEB subresource=")
        )
        visual = last(r"WEB surface=([a-z]+)", current)
        settling = max(4.0, quiet) if visual in ("loading", "summary", "empty") else quiet
        if first is not None and not pending and now - max(changed, first) > settling:
            break
        if now - start >= timeout:
            break
        time.sleep(0.04)
    result = describe(events)
    result.update(
        first_ms=None if first is None else round((first - start) * 1000),
        content_ms=None if content is None else round((content - start) * 1000),
        elapsed_ms=round((now - start) * 1000),
        timed_out=now - start >= timeout,
    )
    return result, events
