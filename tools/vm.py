import errno
import json
import os
import queue
import shutil
import subprocess
import threading
import tempfile
import time
from pathlib import Path

import games
import acceleration
from attachments import stage
from guard import verify_image
from machine import SIZE, check_file, initialize_lab, validate_lab
from web.bridge import Channel
from web.link import CARDS
from paths import IMAGE, OUT, ROOT, TOOLS

QEMU = TOOLS / "qemu"
SHARE = QEMU / "share"
CONTROLLERS = ("ide", "sata", "nvme", "virtio")
AUDIO_CARDS = {
    "hda": ["-device", "ich9-intel-hda", "-device", "hda-output,audiodev=output"],
    "ich6": ["-device", "intel-hda", "-device", "hda-output,audiodev=output"],
    "ac97": ["-device", "AC97,audiodev=output"],
    "off": [],
}

def native_link(card: str | None) -> list[str]:
    if card is None:
        return []
    if card not in CARDS:
        raise ValueError("Unsupported native Ethernet adapter")
    return ["-netdev", "user,id=uplink,ipv6=off", "-device", f"{card},netdev=uplink,romfile="]

def command(
    interactive: bool,
    image: Path | None = IMAGE,
    profile: Path | None = None,
    work: Path = OUT,
    apps=(),
    *,
    native: str | None = None,
    controller="ide",
    system: Path | None = None,
    system_size: int | None = SIZE,
    extra_disks: tuple[Path, ...] = (),
    firmware: str = "uefi",
    audio: Path | None = None,
    graphics="std",
    sound="hda",
    usb=None,
    usb_disk=None,
    ram=256,
    accel="tcg",
) -> list[str]:
    if not isinstance(ram, int) or not 96 <= ram <= 4096:
        raise ValueError("Virtual memory size outside the supported test range")
    if firmware not in ("uefi", "bios"):
        raise ValueError("Unsupported firmware mode")
    exe = QEMU / "qemu-system-x86_64.exe"
    code = SHARE / "edk2-x86_64-code.fd"
    bios_rom = SHARE / "bios-256k.bin"
    if not exe.exists() or (firmware == "uefi" and not code.exists()) or (firmware == "bios" and not bios_rom.exists()):
        raise FileNotFoundError("Run python tools/setup.py to prepare the portable VM.")
    if image is not None and not image.is_file():
        raise FileNotFoundError(f"Build {image.name} before starting Lumen.")
    OUT.mkdir(exist_ok=True)

    boot_copy = work / "boot-snapshot.img"
    if work == OUT:
        raise ValueError("A private VM working directory is required.")
    if image is not None:
        with image.open("rb") as source, boot_copy.open("xb") as target:
            shutil.copyfileobj(source, target)
        verify_image(image, boot_copy)

    def local(path):
        value = path.resolve().relative_to(ROOT).as_posix()
        if "," in value:
            raise ValueError("Unsupported comma in VM filename")
        return value

    firmware_args = []
    if firmware == "uefi":
        fw_file = work / "firmware.fd"
        template = SHARE / "edk2-i386-vars.fd"
        variables = template.read_bytes()
        if len(variables) + code.stat().st_size != 4 * 1024 * 1024:
            raise ValueError("Unexpected UEFI firmware size. Re-run tools/setup.py.")
        fw_file.write_bytes(variables + code.read_bytes())
        firmware_args = ["-drive", f"if=pflash,format=raw,file={local(fw_file)}"]
    else:
        firmware_args = ["-bios", str(bios_rom)]
    if system is not None:
        check_file(system, system_size if system_size is not None else system.stat().st_size)
    if image is None and system is None:
        raise ValueError("No boot disk.")
    if profile is not None and (system is not None or interactive):
        raise ValueError("Lab data disks are restricted to isolated tests.")
    if (
        profile is None
        and image is not None
        and image.name in {"Lumen-Lab.img", "Lumen-checks.img"}
    ):
        if interactive:
            raise ValueError("Interactive boots require standalone media.")
        profile = work / "test.data"
    if profile is not None:
        if not profile.exists():
            initialize_lab(profile)
        validate_lab(profile)

    if controller not in CONTROLLERS or (controller != "ide" and profile is not None):
        raise ValueError("Unsupported disk controller.")
    board = "q35" if controller == "sata" else "pc"
    serial = work / "serial.log"
    cpu = acceleration.cpu(accel)
    args = [
        str(exe),
        "-name",
        "Lumen",
        "-L",
        str(SHARE),
        "-machine",
        f"{board},accel={accel},hpet=off",
        "-cpu",
        cpu,
        "-smp",
        "1",
        "-m",
        f"{ram}M",
        "-vga",
        graphics,
        "-nic",
        "none",
        "-serial",
        f"file:{local(serial)}",
        "-rtc",
        "base=utc",
        "-no-reboot",
        "-monitor",
        "none",
        *firmware_args,
    ]
    args.extend(native_link(native))
    if usb is not None:
        if usb not in ("qemu-xhci", "nec-usb-xhci"):
            raise ValueError("Unsupported USB controller")

        args[args.index("-machine") + 1] += ",i8042=off"
        args += [
            "-device",
            f"{usb},id=xhci",
            "-device",
            "usb-kbd,bus=xhci.0",
            "-device",
            "usb-mouse,bus=xhci.0",
        ]
        if usb_disk is not None:
            check_file(usb_disk, SIZE)
            args += [
                "-drive",
                f"file={local(usb_disk)},format=raw,if=none,id=stick,readonly=on",
                "-device",
                "usb-storage,bus=xhci.0,drive=stick,removable=on",
            ]
    if image is not None and image.suffix == ".iso":
        args += [
            "-drive",
            f"file={local(boot_copy)},format=raw,if=none,id=optical,media=cdrom,readonly=on",
            "-device",
            "ide-cd,drive=optical,bus=ide.1,unit=0,bootindex=1",
        ]
    elif image is not None:
        args += [
            "-drive",
            f"file={local(boot_copy)},format=raw,if=none,id=boot,snapshot=on",
            "-device",
            "ide-hd,drive=boot,bus=ide.0,unit=0,bootindex=1",
        ]
    if system is not None:
        index = 1 if image is not None and image.suffix != ".iso" else 0
        target = {
            "ide": f"ide-hd,bus=ide.0,unit={index}",
            "sata": f"ide-hd,bus=ide.{index},unit=0",
            "nvme": "nvme",
            "virtio": "virtio-blk-pci,disable-legacy=on",
        }[controller]
        args += [
            "-drive",
            f"file={local(system)},format=raw,if=none,id=storage",
            "-device",
            f"{target},drive=storage,serial=LUMEN-PC,bootindex=2",
        ]
    for extra_idx, extra_path in enumerate(extra_disks):
        check_file(extra_path, extra_path.stat().st_size)
        args += [
            "-drive",
            f"file={local(extra_path)},format=raw,if=none,id=extra{extra_idx}",
            "-device",
            f"ide-hd,bus=ide.1,unit={1 if (image is not None and image.suffix == '.iso') else extra_idx},drive=extra{extra_idx},serial=OTHER-OS-{extra_idx}",
        ]
    if profile is not None:
        args += [
            "-drive",
            f"file={local(profile)},format=raw,if=none,id=profile",
            "-device",
            "ide-hd,drive=profile,bus=ide.0,unit=1,serial=LUMEN-PROFILE",
        ]
    if graphics not in {"std", "virtio", "qxl", "vmware", "cirrus"}:
        raise ValueError("Unsupported virtual display")
    backend = "dsound,id=output" if interactive else "none,id=output"
    if audio:
        backend = f"wav,id=output,path={local(audio)},out.frequency=48000"
    if sound not in AUDIO_CARDS:
        raise ValueError("Unsupported virtual sound card")
    if sound != "off":
        args += ["-audiodev", backend] + AUDIO_CARDS[sound]
    for name, copy in stage(apps, work):
        args += ["-fw_cfg", f"name=opt/lumen/apps/{name},file={local(copy)}"]
    if interactive:
        args += ["-display", "sdl"]
    else:
        args += ["-display", "none", "-qmp", "stdio"]
    return args

class Guest:
    def __init__(
        self,
        image: Path | None = IMAGE,
        profile: Path | None = None,
        apps=(),
        *,
        controller="ide",
        system: Path | None = None,
        system_size: int | None = SIZE,
        extra_disks: tuple[Path, ...] = (),
        firmware: str = "uefi",
        audio: Path | None = None,
        graphics="std",
        sound="hda",
        web=None,
        transport="e1000",
        clients=0,
        native=None,
        usb=None,
        usb_disk=None,
        ram=256,
        accel="tcg",
    ):
        self.accel = accel
        self.ram = ram
        self.firmware = firmware
        self.system_size = system_size
        self.extra_disks = extra_disks
        if native is not None and web is not None:
            raise ValueError("Choose one network backend.")
        self.usb = usb
        self.usb_disk = usb_disk
        self.native = native
        self.controller = controller
        self.system = system
        self.web = Channel(web, transport) if web is not None else None
        self.clients = clients
        self.audio = audio
        self.sound = sound
        self.graphics = graphics
        self.apps = apps
        self.image = image
        self.profile = profile
        self.responses = queue.Queue()

    def __enter__(self):
        OUT.mkdir(exist_ok=True)
        self.workspace = tempfile.TemporaryDirectory(dir=OUT)
        try:
            self._start(Path(self.workspace.name))
        except BaseException:
            self.workspace.cleanup()
            raise
        return self

    def _start(self, work):
        args = command(
            False,
            self.image,
            self.profile,
            work,
            self.apps,
            controller=self.controller,
            system=self.system,
            system_size=self.system_size,
            extra_disks=self.extra_disks,
            firmware=self.firmware,
            audio=self.audio,
            graphics=self.graphics,
            sound=self.sound,
            native=self.native,
            usb=self.usb,
            usb_disk=self.usb_disk,
            ram=self.ram,
            accel=self.accel,
        )
        args.extend(games.arguments(self.clients))
        if self.web:
            args.extend(self.web.arguments())
        self.serial = work / "serial.log"
        self.serial.write_bytes(b"")
        self.process = subprocess.Popen(
            args,
            cwd=ROOT,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            text=True,
            encoding="utf-8",
            creationflags=0x08000000 if os.name == "nt" else 0,
        )
        threading.Thread(target=self._read, daemon=True).start()
        try:
            if self.web:
                self.web.attach(self.process)
            if "QMP" not in self._next():
                raise RuntimeError("Invalid QMP handshake")
            self.execute("qmp_capabilities")
            return self
        except BaseException:
            self.close()
            raise

    def _read(self):
        try:
            for line in self.process.stdout:
                self.responses.put(json.loads(line))
        finally:
            self.responses.put(None)

    def _next(self):
        response = self.responses.get(timeout=15)
        if response is None:
            raise RuntimeError(f"QEMU exited early\n{self.log()[-1200:]}")
        return response

    def execute(self, name, **args):
        pipe = self.process.stdin
        pipe.write(json.dumps({"execute": name, "arguments": args}) + "\n")
        pipe.flush()
        while True:
            reply = self._next()
            if "event" in reply:
                continue
            if "error" in reply:
                raise RuntimeError(f"QMP {name}: {reply['error']}")
            return reply["return"]

    def log(self):
        return self.serial.read_bytes().decode("utf-8", "replace").replace("\r", "")

    def wait(self, marker, timeout=30, after=0):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            log = self.log()
            if "KERNEL PANIC" in log or "KERNEL FAULT" in log:
                raise RuntimeError(log[-1500:])
            if marker in log[after:]:
                return
            if self.process.poll() is not None:
                break
            time.sleep(0.05)
        if self.process.poll() is None:
            self.capture("timeout")
        raise TimeoutError(f"Missing guest output {marker!r}\n{self.log()[-1800:]}")

    def capture(self, name):
        self.execute("screendump", filename=f"out/{name}.png", format="png")

    def key(self, *keys):
        self.execute(
            "send-key", keys=[{"type": "qcode", "data": k} for k in keys], **{"hold-time": 40}
        )
        time.sleep(0.10)

    def type_text(self, text):
        names = {".": "dot", " ": "spc", "-": "minus", "/": "slash", "\n": "ret"}
        shifted = {":": "semicolon", "_": "minus", "?": "slash", "+": "equal", "!": "1"}
        for ch in text:
            if ch in shifted:
                self.key("shift", shifted[ch])
            else:
                self.key(names.get(ch, ch))

    def move(self, dx, dy):
        while dx or dy:
            x = max(-80, min(dx, 80))
            y = max(-80, min(dy, 80))
            self.execute(
                "input-send-event",
                events=[
                    {"type": "rel", "data": {"axis": "x", "value": x}},
                    {"type": "rel", "data": {"axis": "y", "value": y}},
                ],
            )
            dx -= x
            dy -= y
            time.sleep(0.025)

    def button(self, down, button="left"):
        self.execute(
            "input-send-event", events=[{"type": "btn", "data": {"button": button, "down": down}}]
        )
        time.sleep(0.16)

    def click(self, button="left"):
        self.button(True, button)
        self.button(False, button)

    def close(self):
        if self.process.poll() is None:
            try:
                self.execute("quit")
                self.process.wait(timeout=4)
            except (OSError, RuntimeError, queue.Empty, subprocess.TimeoutExpired):
                self.process.kill()
                self.process.wait()
        try:
            self.process.stdin.close()
        except OSError as error:
            closed = error.errno == errno.EPIPE or (os.name == "nt" and error.errno == errno.EINVAL)
            if not closed or self.process.returncode is None:
                raise
        finally:
            self.process.stdout.close()

    def __exit__(self, *_):
        try:
            self.close()
        finally:
            self.workspace.cleanup()

if __name__ == "__main__":
    with Guest() as machine:
        machine.wait("DESKTOP ready", timeout=75)
        machine.capture("desktop")
        print(machine.log()[-1000:])
