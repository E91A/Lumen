from pathlib import Path
import tempfile
import time
from unittest.mock import patch

import vm
from guard import image_digest
from install_test import refusal, step
from machine import create_disk
from optical import ISO
from paths import OUT

def device_options(command, read_only):
    def configure(*args, **kwargs):
        config = command(*args, **kwargs)
        drive = next(i for i, arg in enumerate(config) if arg.endswith(",id=storage"))
        device = next(i for i, arg in enumerate(config) if arg.startswith("virtio-blk-pci,"))
        if read_only:
            config[drive] += ",readonly=on"
            config[device] = config[device].replace("disable-legacy=on", "disable-legacy=off")
        else:
            config[device] += ",logical_block_size=4096,physical_block_size=4096"
        return config

    return configure

def rejected(read_only):
    with tempfile.TemporaryDirectory(dir=OUT) as directory:
        disk = Path(directory) / "blank.img"
        create_disk(disk)
        original = image_digest(disk)
        with (
            patch.object(vm, "command", device_options(vm.command, read_only)),
            vm.Guest(image=ISO, system=disk, controller="virtio", ram=128, sound="off") as guest,
        ):
            step(guest, "Welcome", timeout=140)
            guest.key("ret")
            step(guest, "Choose")
            expected = 1 if read_only else 0
            guest.wait(f"SETUP candidates=0 total={expected}", timeout=5)
            if read_only:
                guest.wait("1af4:1001", timeout=5)
                guest.wait("read_only=true", timeout=5)
            else:
                guest.wait("1af4:1042", timeout=5)
            guest.key("ret")
            time.sleep(0.3)
            guest.key("esc")
            step(guest, "Welcome", after=guest.log().find("SETUP page=Choose"), timeout=15)
            if "SETUP page=Confirm" in guest.log() or "SETUP checking" in guest.log():
                raise AssertionError("Setup accepted an unsupported block device")
        if image_digest(disk) != original:
            raise AssertionError("The rejected disk changed")
        kind = "read-only" if read_only else "4 KiB sector"
        print(f"PASS  VirtIO {kind} installation refused and disk unchanged", flush=True)

if __name__ == "__main__":
    rejected(True)
    rejected(False)
    refusal("virtio")
