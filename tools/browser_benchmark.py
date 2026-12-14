import argparse
import json
import re
from statistics import median
import time

import acceleration
from guard import image_digest
from optical import ISO
from paths import OUT
from vm import Guest

def measure(guest, *keys, first=False, timeout=15):
    mark = len(guest.log())
    sequence = [{"type": "qcode", "data": key} for key in keys]
    start = time.perf_counter_ns()
    guest.execute("send-key", keys=sequence, **{"hold-time": 25})
    while (time.perf_counter_ns() - start) < timeout * 1_000_000_000:
        events = guest.log()[mark:]
        match = re.search(r"WEB frame=(\d+) .*? editing=(true|false) worker_kib=(\d+)\n", events)
        if any(s in events for s in ("WEB page stopped", "KERNEL PANIC", "READER response=error")):
            raise RuntimeError(events[-850:])
        if match and (not first or match[1] == "1"):
            elapsed = round((time.perf_counter_ns() - start) / 1e6, 2)

            time.sleep(0.055)
            return elapsed, match[2] == "true", int(match[3])
        time.sleep(0.002)
    raise TimeoutError("No matching frame. Build with --trace-apps.\n" + guest.log()[-650:])

def reach_field(guest, count):
    samples = []
    for _ in range(count):
        elapsed, editing, size = measure(guest, "tab")
        samples.append(elapsed)
        if editing:
            return samples, size
    raise AssertionError("The first editable control was unreachable.")

def open_site(g):
    g.move(1044 - 1153, 151 - 655)
    time.sleep(0.25)
    mark = len(g.log())
    g.click()
    g.wait("READER response=status", after=mark)
    g.move(-645, 123)
    g.key("ctrl", "l")
    g.type_text("www.wikipedia.org")
    load, _, size = measure(g, "ret", first=True, timeout=55)

    mark = len(g.log())
    end = time.monotonic() + 18
    idle = time.monotonic()
    while time.monotonic() < end and time.monotonic() - idle < 1.8:
        log = g.log()
        if "WEB " in log[mark:]:
            mark = len(log)
            idle = time.monotonic()
        time.sleep(0.04)
    return load, size

def trial(accel, live):
    with Guest(
        image=ISO, sound="off", ram=128, accel=accel, native="e1000" if live else None
    ) as guest:
        guest.wait("SETUP page=Welcome", timeout=140)
        guest.key("down")
        guest.key("ret")
        guest.wait("DESKTOP ready", timeout=90)
        if live:
            guest.wait("READER response=status")
        opened, _, initial = measure(guest, "ctrl", "b", first=True)
        result = {"home_ms": opened, "home_kib": initial}
        if live:
            result["first_page_frame_ms"], result["first_page_kib"] = open_site(guest)
        times, size = reach_field(guest, 25)
        typing = []
        for key in "lumen":
            duration, editing, size = measure(guest, key)
            if not editing:
                raise AssertionError("Lost focus during text entry.")
            typing.append(duration)
        result.update(
            tab_ms=times,
            tab_median_ms=median(times),
            typing_ms=typing,
            typing_median_ms=median(typing),
            final_worker_kib=size,
        )
        print(result, flush=True)
        return result

def run(accel, live, trials):
    mode = "public" if live else "home"
    report = {
        "image_sha256": image_digest(ISO),
        "accelerator": accel,
        "ram_mib": 128,
        "page": mode,
        "runs": [trial(accel, live) for _ in range(trials)],
    }
    filename = OUT / f"browser-{mode}-{accel}.json"
    filename.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print("PASS ", filename.name, flush=True)

if __name__ == "__main__":
    parser = argparse.ArgumentParser(
        description="Time keystroke to validated browser frame in a disposable 128 MiB VM.\n\nRequires a --trace-apps ISO for frames after the first. The optional live\ntrial uses the public Wikipedia landing page without submitting its form.\nNo part of the site runs on the host. Results contain no user input.\n"
    )
    parser.add_argument("--accel", choices=acceleration.CHOICES, default="auto")
    parser.add_argument("--trials", type=int, default=1, choices=range(1, 11))
    parser.add_argument("--live", action="store_true")
    args = parser.parse_args()
    run(acceleration.choose(args.accel), args.live, args.trials)
