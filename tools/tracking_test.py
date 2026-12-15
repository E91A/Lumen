from unittest.mock import patch

from optical import ISO
from vm import Guest

CASES = (
    "logs.doubleclick.net/img",
    "www.google-analytics.com",
    "site.example/pixel.gif",
    "site.example/t/analytics.js",
    "site.example/cdn-cgi/rum",
    "www.facebook.com/tr",
)

def isolated_link(card):
    if card != "e1000":
        raise ValueError("Unexpected adapter in isolated test")
    return ["-netdev", "hubport,id=isolated,hubid=0", "-device", "e1000,netdev=isolated,romfile="]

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
        for value in CASES:
            guest.key("ctrl", "l")
            guest.type_text(value)
            mark = len(guest.log())
            guest.key("ret")
            guest.wait("READER response=error denied=tracker", after=mark, timeout=8)
            log = guest.log()[mark:]
            if any(s in log for s in ("READER response=page", "WEB start", "NETWORK resource")):
                raise AssertionError("A blocked request started a page or downloaded content")
        guest.capture("tracking-protection")
        if any(value in guest.log() for value in CASES):
            raise AssertionError("An address reached the system log")
        print(
            f"PASS  {len(CASES)} blocked addresses on a guest-only Ethernet hub with no DNS or internet"
        )

if __name__ == "__main__":
    check()
