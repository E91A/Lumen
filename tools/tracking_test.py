import struct
import tempfile
import time
from pathlib import Path
from unittest.mock import patch

from PIL import Image, ImageChops

from optical import ISO
from paths import OUT, ROOT
from vm import Guest

CAPTURE_HEADER = struct.Struct("<IHHIIII")
FRAME_HEADER = struct.Struct("<IIII")
CAPTURE_SIZE = 64
CASES = (
    "www.facebook.com/tr",
    "logs.doubleclick.net/img",
    "www.google-analytics.com",
    "site.example/pixel.gif",
    "site.example/t/analytics.js",
    "site.example/cdn-cgi/rum",
    "site.example/mp/collect",
    "site.example/_vercel/insights/script.js",
    "site.example/gtm-snippet.abc12345.js",
    "site.example/analytics.min.2d68c1af.js",
)

def isolated_link(card, trace):
    if card != "e1000":
        raise ValueError("Unexpected adapter in isolated test")
    filename = trace.relative_to(ROOT).as_posix()
    return [
        "-netdev",
        "hubport,id=isolated,hubid=0",
        "-device",
        "e1000,netdev=isolated,romfile=",
        "-object",
        f"filter-dump,id=wire,netdev=isolated,file={filename},maxlen={CAPTURE_SIZE}",
    ]

def dhcp_discovery(frame):
    if len(frame) < 43 or frame[:6] != b"\xff" * 6 or frame[12:14] != b"\x08\x00":
        return False
    ipv4 = frame[14:]
    if ipv4[0] != 0x45 or ipv4[9] != 17:
        return False
    source, destination = struct.unpack_from("!HH", ipv4, 20)
    return (
        ipv4[12:16] == b"\x00" * 4
        and ipv4[16:20] == b"\xff" * 4
        and (source, destination) == (68, 67)
        and ipv4[28] == 1
    )

def check_frames(data):
    if len(data) < CAPTURE_HEADER.size:
        raise AssertionError("Missing Ethernet capture")
    magic, major, minor, _, _, limit, link = CAPTURE_HEADER.unpack_from(data)
    if (magic, major, minor, limit, link) != (0xA1B2C3D4, 2, 4, CAPTURE_SIZE, 1):
        raise AssertionError("Expected a QEMU Ethernet capture")
    start = CAPTURE_HEADER.size
    count = 0
    while start < len(data):
        if len(data) - start < FRAME_HEADER.size:
            raise AssertionError("Incomplete Ethernet record")
        _, _, size, length = FRAME_HEADER.unpack_from(data, start)
        start += FRAME_HEADER.size
        frame = data[start : start + size]
        if len(frame) != size or size != min(limit, length):
            raise AssertionError("Incomplete Ethernet frame")
        if not dhcp_discovery(frame):
            raise AssertionError("Unexpected traffic on a hub limited to DHCP discovery")
        count += 1
        start += size
    return count

def check_typing(guest, trace):
    for value in ("example.org", "a sample query"):
        guest.key("ctrl", "l")
        guest.type_text(value)
        time.sleep(0.5)
        if check_frames(trace.read_bytes()):
            raise AssertionError("Opening Browser or typing sent an Ethernet frame")
    print("PASS  no Ethernet frames before submitting an address or search")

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
    with tempfile.TemporaryDirectory(dir=OUT) as directory:
        trace = Path(directory) / "guest.pcap"
        check_guest(trace, control=False)
        if check_frames(trace.read_bytes()):
            raise AssertionError("A denied address sent traffic on the isolated hub")
        print(f"PASS  {len(CASES)} blocked addresses, zero Ethernet frames including DHCP and DNS")
        control = Path(directory) / "control.pcap"
        check_guest(control, control=True)
        count = check_frames(control.read_bytes())
        if not count:
            raise AssertionError("Missing DHCP traffic to confirm the hub recorded frames")
        print(f"PASS  separate control guest sent DHCP after an allowed address ({count} frames)")

def check_guest(trace, *, control):
    with (
        patch("vm.native_link", side_effect=lambda card: isolated_link(card, trace)) as adapter,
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
        if control:
            guest.key("ctrl", "l")
            guest.type_text("www.iana.org")
            mark = len(guest.log())
            guest.key("ret")
            guest.wait("READER response=status", after=mark, timeout=16)
            deadline = time.monotonic() + 8
            while not check_frames(trace.read_bytes()) and time.monotonic() < deadline:
                time.sleep(0.25)
            return
        check_typing(guest, trace)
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
        mark = len(guest.log())
        guest.key("alt", "f4")
        guest.wait("NETWORK released_kib=512 remaining_kib=0", after=mark, timeout=16)
        if "NETWORK idle_kib=" in guest.log():
            raise AssertionError("A blocked address reserved a transfer pool")
        print("PASS  no transfer pool on denied visits and all network memory released")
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

if __name__ == "__main__":
    check()
