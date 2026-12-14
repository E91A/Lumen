import argparse
import json
import re
from statistics import median
import time

from guard import image_digest
from optical import ISO
from paths import OUT
from vm import Guest

def timed_input(g, marker, *keys, timeout=30):
    offset = len(g.log())
    begin = time.perf_counter_ns()
    sequence = [{"type": "qcode", "data": k} for k in keys]
    g.execute("send-key", keys=sequence, **{"hold-time": 30})
    while marker not in g.log()[offset:]:
        if (time.perf_counter_ns() - begin) / 1e9 > timeout:
            raise TimeoutError(f"{marker!r} missing. {g.log()[-800:]}")
        time.sleep(0.005)
    elapsed = (time.perf_counter_ns() - begin) / 1e6
    time.sleep(0.12)
    return round(elapsed, 2)

def sample():
    with Guest(image=ISO, sound="off") as g:
        g.wait("SETUP page=Welcome", timeout=140)
        g.key("down")
        ready = timed_input(g, "DESKTOP ready", "ret")
        log = g.log()
        values = re.search(r"DESKTOP ready ticks=\d+ used=(\d+)KiB", log)
        if not values:
            raise AssertionError(log[-800:])
        used = int(values.group(1))
        time.sleep(0.45)
        files = timed_input(g, "focus=Some(Files)", "ctrl", "e")
        terminal = timed_input(g, "focus=Some(Terminal)", "ctrl", "t")
        runs = []
        for _ in range(3):
            g.type_text("hello.exe")
            runs.append(timed_input(g, "APP exit=hello.exe code=0", "ret"))
        if "APP fault=" in g.log() or "KERNEL PANIC" in g.log():
            raise AssertionError(g.log()[-800:])
        return {
            "desktop_kib": used,
            "live_ready_ms": ready,
            "files_ms": files,
            "terminal_ms": terminal,
            "hello_median_ms": median(runs),
        }

def run(name, trials):
    data = {
        "machine": "QEMU TCG, 1 CPU, 256 MiB, VGA 1280x800, no audio or network",
        "image_sha256": image_digest(ISO),
        "runs": [],
    }
    for _ in range(trials):
        row = sample()
        data["runs"].append(row)
        print(row, flush=True)
    data["median"] = {key: median(r[key] for r in data["runs"]) for key in data["runs"][0]}
    report = OUT / f"performance-{name}.json"
    report.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    print(f"PASS  {report.name}  {data['median']}")

if __name__ == "__main__":
    parser = argparse.ArgumentParser(
        description="Repeatable UI timings and kernel page-accounting samples in QEMU TCG.\nElapsed times include emulation, device latency and host scheduling.\n"
    )
    parser.add_argument("--trials", type=int, default=3, choices=range(1, 11))
    parser.add_argument("--name", default="current", choices=("baseline", "optimized", "current"))
    options = parser.parse_args()
    run(options.name, options.trials)
