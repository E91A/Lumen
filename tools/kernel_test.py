import re

from paths import CHECKS, OUT
from samples import SAMPLES
from vm import Guest

def check(ram=128):
    with Guest(image=CHECKS, ram=ram, apps=[OUT / "apps/hello.exe"]) as guest:
        guest.wait("DESKTOP ready", timeout=100)
        log = guest.log()
        for test in (
            "kernel-pool",
            "kernel-image",
            "process-reclaim",
            "entry-map",
            "nx_stack",
            "stack_guard",
            "supervisor",
            "kernel_hidden",
            "samples",
        ):
            if f"TEST {test}=pass" not in log:
                raise AssertionError("Missing CPU diagnostic " + test)
        errors = re.findall(r"APP fault=hello.exe vector=14 error=(0x[0-9a-f]+)", log)
        if [int(v, 16) & 0x17 for v in errors] != [0x15, 0x14, 0x15, 0x14]:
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
        pages = re.findall(r"TEST kernel-pool=pass large=(\d+) checked=(\d+)", log)
        large = sum(int(n) for n, _ in pages)
        count = sum(int(n) for _, n in pages)
        banks = re.search(r"KERNEL page pool=(\d+)KiB banks=(\d+)", log)
        if not banks or len(pages) != int(banks[2]) or count * 4 != int(banks[1]) or not large:
            raise AssertionError("The kernel did not check each mapped memory bank")
        if "TEST entry-map=pass pages=11" not in log:
            raise AssertionError("Unexpected supervisor entry mapping")
        print(
            f"PASS  {ram} MiB across {len(pages)} banks, {count} kernel pages checked ({large} large mappings)"
        )
        print(
            f"PASS  four CPU protection checks, {len(SAMPLES)} PE programs and no attachment autostart"
        )

if __name__ == "__main__":
    for size in (96, 128, 256):
        check(size)
