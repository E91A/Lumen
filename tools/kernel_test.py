import re

from paths import CHECKS, OUT
from samples import SAMPLES
from vm import Guest

def check():
    with Guest(image=CHECKS, apps=[OUT / "apps/hello.exe"]) as guest:
        guest.wait("DESKTOP ready", timeout=100)
        log = guest.log()
        for test in ("kernel-pool", "nx_stack", "stack_guard", "supervisor", "samples"):
            if f"TEST {test}=pass" not in log:
                raise AssertionError("Missing CPU diagnostic " + test)
        errors = re.findall(r"APP fault=hello.exe vector=14 error=(0x[0-9a-f]+)", log)
        if [int(v, 16) & 0x17 for v in errors] != [0x15, 0x14, 0x15]:
            raise AssertionError(f"Unexpected fault sequence {errors}")
        results = re.findall(r"APP exit=([a-z0-9]+)\.exe code=(\d+) calls=", log)
        if results != [(sample, "0") for sample in SAMPLES]:
            raise AssertionError(f"Unexpected sample results {results}")
        for expected in (
            "Hello from a Windows executable!",
            "78498",
            "Welcome, Ada",
            "This window came from a Windows application.",
            "Private file round trip",
            "Elapsed",
            "5050",
            "Sound unavailable.",
            "abi=X86",
            "abi=X64",
            "attached=1",
            "WP=1 NX=1",
        ):
            if expected not in log:
                raise AssertionError("Missing diagnostic output " + expected)
        if "APP start=hello-2.exe" in log:
            raise AssertionError("External attachment started without a prompt")
        pages = re.search(r"TEST kernel-pool=pass large=(\d+) checked=(\d+)", log)
        if not pages or int(pages[1]) < 1:
            raise AssertionError("The kernel did not validate any large page")
        print(f"PASS  {pages[2]} kernel pages checked ({pages[1]} large mappings)")
        print(
            f"PASS  three CPU protection checks, {len(SAMPLES)} PE programs and no attachment autostart"
        )

if __name__ == "__main__":
    check()
