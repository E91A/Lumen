import time

from paths import OUT
from web.measure import changed_pixels, describe, observe

TYPED = {"list": "apples", "insert": "lime", "guess": "56", "name": "sunny", "missing": ""}
ACTIONS = frozenset((*TYPED, "button", "switch", "choice", "chapter", "filter", "resize", "slot"))
EXAMPLES = (
    "mdn.github.io/learning-area/",
    "mdn.github.io/dom-examples/",
    "mdn.github.io/web-components-examples/",
)

def key_frame(guest, key):
    mark = len(guest.log())
    guest.key(key)
    guest.wait("WEB frame=", after=mark, timeout=4)

def prepare(guest, action):
    if action in ("resize", "slot"):
        return
    mark = len(guest.log())
    guest.key("tab")
    if action in TYPED:
        guest.wait("editing=true", after=mark, timeout=4)
        guest.type_text(TYPED[action])
        guest.key("tab")
        if action == "missing":
            guest.key("tab")
    elif action in ("choice", "filter"):
        guest.wait("editing=true", after=mark, timeout=4)
    time.sleep(0.25)

def activate(browser, action):
    guest = browser.guest
    if action in ("choice", "filter"):
        key_frame(guest, "ret")
        key_frame(guest, "down")
        if action == "filter":
            key_frame(guest, "ret")
            key_frame(guest, "tab")
            key_frame(guest, "tab")
    start = len(guest.log())
    clock = time.monotonic()
    if action == "resize":
        browser.click(1047, 96)
    elif action == "slot":
        browser.click(313, 301)
    else:
        guest.key("spc" if action == "switch" else "ret")
    if action in ("filter", "chapter", "choice"):
        result, _ = observe(guest, start, clock, timeout=12)
        return result
    deadline = time.monotonic() + 3
    while time.monotonic() < deadline:
        events = guest.log()[start:]
        if "WEB frame=" in events or "WEB page stopped" in events:
            break
        time.sleep(0.05)
    time.sleep(0.42)
    return describe(guest.log()[start:])

def interact(browser, case, stage):
    if not case.address.startswith(EXAMPLES) or case.activity not in ACTIONS:
        raise ValueError("Only MDN examples have input tests")
    guest = browser.guest
    mark = len(guest.log())
    prepare(guest, case.activity)
    before = f"survey-{case.name}-before"
    after = f"survey-{case.name}-after"
    guest.capture(before)
    try:
        result = activate(browser, case.activity)
        guest.capture(after)
    finally:
        if case.activity == "resize":
            step = len(guest.log())
            browser.click(1195, 39)
            guest.wait("WEB frame=", after=step, timeout=4)
    pixels = changed_pixels(OUT / (before + ".png"), OUT / (after + ".png"))
    stage.update(
        input_maximized=case.activity == "resize",
        input_before=before + ".png",
        input_after=after + ".png",
        input_changed_pixels=pixels,
        input_result=result,
    )
    if "WEB page stopped" in guest.log()[mark:]:
        stage["state"] = "stopped"
        return False
    if result.get("timed_out"):
        stage["timed_out"] = True
        return False
    return result["state"] == "content" and pixels > 0
