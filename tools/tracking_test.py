import time
from unittest.mock import patch

from PIL import Image, ImageChops

from optical import ISO
from paths import OUT
from vm import Guest

CASES = (
    "www.facebook.com/tr",
    "logs.doubleclick.net/img",
    "www.google-analytics.com",
    "site.example/pixel.gif",
    "site.example/t/analytics.js",
    "site.example/cdn-cgi/rum",
    "site.example/mp/collect",
    "site.example/_vercel/insights/script.js",
)

def isolated_link(card):
    if card != "e1000":
        raise ValueError("Unexpected adapter in isolated test")
    return ["-netdev", "hubport,id=isolated,hubid=0", "-device", "e1000,netdev=isolated,romfile="]

def panel(guest, name):
    time.sleep(0.35)
    guest.capture(name)
    with Image.open(OUT / f"{name}.png") as shot:
        return shot.convert("RGB").crop((761, 504, 1097, 615))

def check_report(g):
    original = panel(g, "tracking-protection")
    g.key("ctrl", "i")
    keyboard = panel(g, "tracking-rules")
    if not ImageChops.difference(original, keyboard).getbbox():
        raise AssertionError("Ctrl+I did not open the tracker report")
    g.key("esc")
    closed = panel(g, "tracking-dismissed")
    if ImageChops.difference(original, closed).getbbox():
        raise AssertionError("Dismissing the tracker report changed the page")
    g.move(1047 - 1153, 650 - 655)
    time.sleep(0.25)
    g.click()
    pointer = panel(g, "tracking-shield")
    if ImageChops.difference(keyboard, pointer).getbbox():
        raise AssertionError("The shield and Ctrl+I opened different reports")
    g.key("esc")
    g.move(648 - 1047, 412 - 650)
    time.sleep(0.25)
    g.click()
    details = panel(g, "tracking-details")
    if ImageChops.difference(keyboard, details).getbbox():
        raise AssertionError("Privacy details did not open the same report")
    g.key("esc")
    g.move(516 - 648, 0)
    time.sleep(0.25)
    mark = len(g.log())
    g.click()
    g.wait("WEB frame=1", after=mark, timeout=12)
    if "READER response=" in g.log()[mark:]:
        raise AssertionError("Back from the first blocked visit retried the URL")

def check():
    with (
        patch("vm.native_link", side_effect=isolated_link) as adapter,
        Guest(image=ISO, native="e1000", ram=128, sound="off") as guest,
    ):
        adapter.assert_called_once_with("e1000")
        guest.wait("SETUP page=Welcome", timeout=140)
        guest.key("down")
        guest.key("ret")
        guest.wait("DESKTOP ready", timeout=90)
        guest.wait("READER response=status")
        guest.key("ctrl", "b")
        guest.wait("WEB frame=1", timeout=30)
        for index, value in enumerate(CASES):
            guest.key("ctrl", "l")
            guest.type_text(value)
            mark = len(guest.log())
            guest.key("ret")
            guest.wait("READER response=error denied=tracker", after=mark, timeout=8)
            log = guest.log()[mark:]
            if any(s in log for s in ("READER response=page", "WEB start", "NETWORK resource")):
                raise AssertionError("A blocked request started a page or downloaded content")
            if index == 0:
                check_report(guest)
        if any(
            value in guest.log()
            for value in (
                *CASES,
                "doubleclick.net",
                "google-analytics.com",
                "Facebook pixel",
                "pixel.gif",
                "Google Analytics",
                "Vercel Analytics",
            )
        ):
            raise AssertionError("An address reached the system log")
        print(
            "PASS  tracker details agree for keyboard and pointer and do not enter the system log"
        )
        print(
            f"PASS  {len(CASES)} blocked addresses on a guest-only Ethernet hub with no DNS or internet"
        )

if __name__ == "__main__":
    check()
