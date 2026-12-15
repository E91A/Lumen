import argparse
import json
import re
import time
from collections import Counter
from datetime import datetime, timezone

import acceleration
from guard import image_digest
from optical import ISO
from paths import OUT
from vm import Guest
from web.cases import CASES
from web.report import write as write_report
from web.measure import changed_pixels, observe

class Browser:
    def __init__(self, guest):
        self.guest = guest
        self.position = (1153, 655)

    def click(self, x, y):
        before = self.position
        self.guest.move(x - before[0], y - before[1])
        self.position = (x, y)
        time.sleep(0.18)
        self.guest.click()

    def open(self):
        g = self.guest
        g.wait("SETUP page=Welcome", timeout=140)
        g.key("down")
        g.key("ret")
        g.wait("DESKTOP ready", timeout=90)
        g.wait("READER response=status")
        g.key("ctrl", "b")
        g.wait("WEB frame=1", timeout=30)
        if "WEB surface=content" not in g.log():
            raise RuntimeError("The live survey requires a --trace-apps or diagnostic image.")
        before = len(g.log())
        self.click(1044, 151)
        g.wait("READER response=status", after=before)

    def address(self, value):
        g = self.guest
        g.key("ctrl", "l")
        for ch in value:
            if ch.isupper():
                g.key("shift", ch.lower())
            else:
                g.type_text(ch)

    def measure(self, case, stage, trigger):
        mark = len(self.guest.log())
        start = time.monotonic()
        trigger()
        info, events = observe(self.guest, mark, start)
        info["stage"] = stage
        info["capture"] = f"survey-{case.name}-{stage}.png"
        self.guest.capture(info["capture"][:-4])
        return info, events

    def interact(self, case, stage):
        if not case.address.startswith(
            ("mdn.github.io/learning-area/", "mdn.github.io/dom-examples/")
        ):
            raise ValueError("Only MDN examples have input tests")
        g = self.guest
        mark = len(g.log())
        g.key("tab")
        text = {"list": "apples", "insert": "lime", "guess": "56", "name": "sunny", "missing": ""}
        if case.activity in text:
            g.wait("editing=true", after=mark, timeout=4)
            g.type_text(text[case.activity])
            g.key("tab")
            if case.activity == "missing":
                g.key("tab")
        elif case.activity == "choice":
            g.wait("editing=true", after=mark, timeout=4)
        elif case.activity not in ("button", "switch"):
            raise ValueError("Unknown input scenario")
        time.sleep(0.25)
        before = f"survey-{case.name}-before"
        after = f"survey-{case.name}-after"
        g.capture(before)
        start = len(g.log())
        if case.activity == "choice":
            for key in ("ret", "down"):
                step = len(g.log())
                g.key(key)
                g.wait("WEB frame=", after=step, timeout=4)
            start = len(g.log())
        g.key("spc" if case.activity == "switch" else "ret")
        deadline = time.monotonic() + 3
        while time.monotonic() < deadline:
            events = g.log()[start:]
            if "WEB frame=" in events or "WEB page stopped" in events:
                break
            time.sleep(0.05)
        time.sleep(0.95 if case.activity == "choice" else 0.42)
        g.capture(after)
        events = g.log()[start:]
        pixels = changed_pixels(OUT / (before + ".png"), OUT / (after + ".png"))
        stage.update(
            input_before=before + ".png", input_after=after + ".png", input_changed_pixels=pixels
        )
        if "WEB page stopped" in g.log()[mark:]:
            stage["state"] = "stopped"
            return False
        return "WEB surface=content " in events and pixels > 0

    def visit(self, case):
        self.address(case.address)
        initial, events = self.measure(case, "default", lambda: self.guest.key("ret"))
        stages = [initial]
        permission = re.search(r"WEB permissions script=(true|false) external=(true|false)", events)
        if (
            case.scripts
            and permission
            and permission[1] == "true"
            and initial["state"] != "stopped"
            and not initial["timed_out"]
        ):
            active, _ = self.measure(case, "active", lambda: self.click(895, 649))
            stages.append(active)
        if (
            case.external
            and permission
            and permission[2] == "true"
            and stages[-1]["state"] != "stopped"
            and not stages[-1]["timed_out"]
        ):
            x = 766 if permission[1] == "true" else 895
            external, _ = self.measure(case, "external", lambda: self.click(x, 649))
            stages.append(external)
        if (
            case.activity
            and (not case.scripts or stages[-1]["stage"] == "active")
            and stages[-1]["state"] == "content"
        ):
            try:
                stages[-1]["input_changed_frame"] = self.interact(case, stages[-1])
            except TimeoutError:
                stages[-1]["input_changed_frame"] = False
        return dict(name=case.name, address=case.address, stages=stages)

def run(iso, accel, names, ram=128):
    wanted = set(names)
    cases = [case for case in CASES if not wanted or case.name in wanted]
    if not cases or wanted.difference(c.name for c in cases):
        raise ValueError("Unknown web test case")
    report = dict(
        image_sha256=image_digest(iso),
        ram_mib=ram,
        accel=accel,
        started=datetime.now(timezone.utc).isoformat(),
        pages=[],
    )
    target = OUT / "browser-survey.json"
    with Guest(image=iso, sound="off", native="e1000", ram=ram, accel=accel) as guest:
        browser = Browser(guest)
        browser.open()
        for case in cases:
            result = browser.visit(case)
            report["pages"].append(result)
            target.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
            end = result["stages"][-1]
            print(
                case.name,
                " -> ".join(s["state"] for s in result["stages"]),
                end["surface"],
                end["worker_peak_kib"],
                end.get("input_changed_frame", ""),
                flush=True,
            )
    print(dict(Counter(row["stages"][-1]["state"] for row in report["pages"])))
    print(
        target.name,
        len(report["pages"]),
        "pages observed. Review captures for visual accuracy.",
        flush=True,
    )
    print("Capture gallery", write_report(target).name, flush=True)
    return report

if __name__ == "__main__":
    parser = argparse.ArgumentParser(
        description="Review public signed-out sites in a disposable QEMU guest with a --trace-apps installation image."
    )
    parser.add_argument("--accel", choices=acceleration.CHOICES, default="auto")
    parser.add_argument("--live", action="store_true", required=True)
    parser.add_argument("--case", action="append", choices=[c.name for c in CASES], default=[])
    args = parser.parse_args()
    run(ISO, acceleration.choose(args.accel), args.case)
