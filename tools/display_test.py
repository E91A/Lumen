import argparse
import time
from PIL import Image, ImageChops

from paths import OUT
from vm import Guest

ADAPTERS = {
    "std": "1234:1111",
    "virtio": "1af4:1050",
    "vmware": "15ad:0405",
    "qxl": "1b36:0100",
    "cirrus": "1013:00b8",
}

def cursor(guest, pixels):
    area = (0, 0, pixels.width, pixels.height - 90)
    for dx, dy, name in [(-780, -350, "moved"), (780, 350, "restored")]:
        guest.move(dx, dy)
        time.sleep(0.55)
        path = f"display-virtio-{name}"
        guest.capture(path)
        with Image.open(OUT / (path + ".png")) as changed:
            difference = ImageChops.difference(changed.convert("RGB"), pixels).crop(area)
        if bool(difference.getbbox()) != (name == "moved"):
            raise AssertionError(f"Incorrect VirtIO pointer repaint after {name}")

def check(selected=None):
    for adapter in selected or ADAPTERS:
        with Guest(graphics=adapter) as guest:
            guest.wait("DESKTOP ready", timeout=90)
            if ADAPTERS[adapter] not in guest.log():
                raise AssertionError(f"Unexpected {adapter} PCI identity")
            if adapter == "virtio" and "GPU virtio 2D ready" not in guest.log():
                raise AssertionError(
                    f"Native Virtio GPU driver did not bind.\n{guest.log()[-1100:]}"
                )
            if adapter == "vmware" and "display=VMware SVGA II" not in guest.log():
                raise AssertionError("Native SVGA II driver did not bind")
            guest.key("ctrl", "e")
            guest.wait("focus=Some(Files)")
            time.sleep(0.35)
            guest.capture("display-" + adapter)
            with Image.open(OUT / ("display-" + adapter + ".png")) as screen:
                if screen.width < 1024 or screen.height < 720:
                    raise AssertionError(f"Wrong size on {adapter}")

                pixels = screen.convert("RGB")
                mark = sum(
                    r > 160 and g < 170 and b < 100
                    for r, g, b in pixels.crop((20, 20, 55, 62)).get_flattened_data()
                )
                text = sum(
                    min(c) > 160 for c in pixels.crop((100, 100, 540, 550)).get_flattened_data()
                )
                if mark < 40 or text < 350:
                    raise AssertionError(f"Missing desktop for {adapter}. Logo {mark}, text {text}")
                if adapter == "virtio":
                    cursor(guest, pixels)
                print(
                    f"PASS  {adapter} {screen.width}x{screen.height} {ADAPTERS[adapter]}",
                    flush=True,
                )

if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--adapter", action="append", choices=list(ADAPTERS))
    check(parser.parse_args().adapter)
