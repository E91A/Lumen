import argparse
import re
import time

from optical import ISO
from vm import Guest

def check(ram, *, web=False):
    with Guest(image=ISO, sound="off", ram=ram) as g:
        end = time.monotonic() + 120
        while "SETUP page=Welcome" not in g.log():
            if "BOOT failed" in g.log() or "KERNEL PANIC" in g.log() or time.monotonic() >= end:
                raise RuntimeError(f"{ram} MiB startup failed.\n{g.log()[-800:]}")
            time.sleep(0.1)
        g.key("down")
        g.key("ret")
        g.wait("DESKTOP ready", timeout=60)
        if web:
            g.key("ctrl", "b")
            g.wait("WEB frame", timeout=30)
        g.key("ctrl", "t")
        g.wait("focus=Some(Terminal)")
        time.sleep(0.45)
        for _ in range(3):
            start = len(g.log())
            g.type_text("hello.exe\n")
            g.wait("APP exit=hello.exe code=0", after=start, timeout=16)
        sizes = re.search(r"DESKTOP ready ticks=\d+ used=(\d+)KiB", g.log())
        pool = re.search(r"KERNEL page pool=(\d+)KiB banks=(\d+)", g.log())
        if not sizes or int(sizes[1]) > 20480 or not pool:
            raise AssertionError(g.log()[-1300:])
        if "KERNEL PANIC" in g.log() or "APP fault=" in g.log():
            raise AssertionError(g.log()[-1300:])
        print(
            f"PASS  {ram} MiB | pool {int(pool[1]) / 1024:.1f} MiB in {pool[2]} bank(s) | "
            f"desktop {int(sizes[1]) / 1024:.1f} MiB | 3 native launches",
            flush=True,
        )

if __name__ == "__main__":
    parser = argparse.ArgumentParser(
        description="Boot a RAM-constrained PC, then check useful application work."
    )
    parser.add_argument("--ram", action="append", type=int)
    parser.add_argument("--web", action="store_true")
    args = parser.parse_args()
    for size in args.ram or [192]:
        check(size, web=args.web)
