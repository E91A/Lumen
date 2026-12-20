import argparse
import json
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
from web.actions import interact
from web.measure import observe
from web.view import SurveyView

class Browser:
    def __init__(self, guest, view=SurveyView()):
        self.guest = guest
        self.view = view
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
        self.view.prepare(self)
        g.key("ctrl", "b")
        g.wait("WEB frame=1", timeout=30)
        self.view.fit(g)
        if "WEB surface=content" not in g.log():
            raise RuntimeError("The live survey requires a --trace-apps or diagnostic image.")
        if "NETWORK ready_kib=" in g.log():
            raise AssertionError("Opening the local start page activated the network")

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
        info["capture"] = f"survey-{case.name}-{stage}{self.view.suffix}.png"
        self.guest.capture(info["capture"][:-4])
        return info, events

    def visit(self, case):
        self.address(case.address)
        initial, _ = self.measure(case, "automatic", lambda: self.guest.key("ret"))
        stages = [initial]
        if (
            self.view.interactive
            and case.activity
            and not initial["timed_out"]
            and initial["state"] == "content"
        ):
            try:
                stages[-1]["input_changed_frame"] = interact(self, case, stages[-1])
            except TimeoutError:
                stages[-1]["input_changed_frame"] = False
        return dict(name=case.name, address=case.address, stages=stages)

def run(iso, accel, names, ram=128, view=SurveyView()):
    wanted = set(names)
    cases = [case for case in CASES if not wanted or case.name in wanted]
    if not cases or wanted.difference(c.name for c in cases):
        raise ValueError("Unknown web test case")
    report = dict(
        image_sha256=image_digest(iso),
        ram_mib=ram,
        browsing="automatic",
        accel=accel,
        started=datetime.now(timezone.utc).isoformat(),
        pages=[],
        **view.metadata(),
    )
    target = OUT / f"browser-survey{view.suffix}.json"
    with Guest(image=iso, sound="off", native="e1000", ram=ram, accel=accel) as guest:
        browser = Browser(guest, view)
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
    parser.add_argument(
        "--desktop",
        action="store_true",
        help="Capture a maximized light browser at 1920x1080 without scripted input checks.",
    )
    parser.add_argument(
        "--french",
        action="store_true",
        help="Request French pages in the guest without scripted input checks.",
    )
    args = parser.parse_args()
    view = SurveyView(desktop=args.desktop, french=args.french)
    run(ISO, acceleration.choose(args.accel), args.case, view=view)
