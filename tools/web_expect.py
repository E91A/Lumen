import time

from PIL import Image
from paths import OUT

def pixel(g, name, xy, expected, timeout=14):
    deadline = time.monotonic() + timeout
    while True:
        g.capture(name)
        with Image.open(OUT / (name + ".png")) as image:
            color = image.getpixel(xy)[:3]
        if color == expected:
            return
        if time.monotonic() > deadline:
            raise AssertionError(f"Expected {expected} at {xy}, got {color}.\n{g.log()[-1200:]}")
        time.sleep(0.25)

FOCUS_RING = (57, 131, 216)
HOME_FOCUS = (
    ("search", (909, 219), (255, 130, 72)),
    ("all", (325, 280), FOCUS_RING),
    ("local", (369, 280), FOCUS_RING),
    ("web", (505, 280), FOCUS_RING),
    ("converter", (363, 315), FOCUS_RING),
)
