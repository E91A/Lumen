import struct
import subprocess
import tempfile
from pathlib import Path

from compiler import check_paths, path_flags
from paths import OUT, ROOT, TARGET

BOOT_DIR = OUT / "boot"
MBR_BIN = BOOT_DIR / "mbr.bin"
CDBOOT_BIN = BOOT_DIR / "cdboot.bin"
STAGE2_BIN = BOOT_DIR / "stage2.bin"
UEFI_BOOT_BIN = BOOT_DIR / "bootx64.efi"

MAX_STAGE2_BYTES = 256 * 1024

def extract_coff_section(obj: bytes, section: bytes, size: int) -> bytes:
    if len(obj) < 20:
        raise ValueError("Truncated COFF file header")
    machine, count, optional = struct.unpack_from("<HH12xH", obj)
    if machine != 0x8664 or optional or len(obj) < 20 + count * 40:
        raise ValueError("Invalid x86-64 COFF section table")
    for start in range(20, 20 + count * 40, 40):
        name, length, offset, relocations = struct.unpack_from("<8s8xII8xH", obj, start)
        if name.rstrip(b"\0") != section:
            continue
        if relocations or length != size or offset < 20 + count * 40 or offset + length > len(obj):
            raise ValueError(f"Invalid size, offset or unresolved relocations for {section!r}")
        return obj[offset : offset + length]
    raise ValueError(f"Missing COFF section {section!r}")

def assemble_bios() -> tuple[bytes, bytes, bytearray]:
    with tempfile.TemporaryDirectory(dir=OUT) as work:
        obj = Path(work) / "boot.obj"
        subprocess.run(
            [
                "rustc",
                "--edition=2021",
                "--crate-type=lib",
                f"--target={TARGET}",
                "--emit=obj",
                "-o",
                obj,
                "crates/boot-bios/asm/boot.rs",
            ],
            cwd=ROOT,
            check=True,
        )
        data = obj.read_bytes()
    mbr = extract_coff_section(data, b".mbr", 440)
    cdboot = extract_coff_section(data, b".cdboot", 2048)
    stub = bytearray(extract_coff_section(data, b".stub", 4096))
    if mbr[426:428] != b"LB" or mbr[438:440] != b"LM":
        raise ValueError("Invalid MBR descriptor markers")
    if cdboot[2032:2036] != b"LCDB":
        raise ValueError("Invalid El Torito CD boot descriptor marker")
    if stub[0x3F0:0x3F4] != b"LBS2":
        raise ValueError("Invalid Stage 2 stub header marker")
    return mbr, cdboot, stub

def build_manager(firmware: str, locked: bool, extra=()) -> bytes:
    subprocess.run(
        [
            "cargo",
            "build",
            "--manifest-path",
            f"crates/boot-{firmware}/Cargo.toml",
            "--target-dir",
            "target/boot",
            *path_flags(TARGET, extra),
            "--release",
            "--offline",
            *(["--locked"] if locked else []),
            "--target",
            TARGET,
        ],
        cwd=ROOT,
        check=True,
    )
    image = (ROOT / "target/boot" / TARGET / f"release/lumen-boot-{firmware}.efi").read_bytes()
    check_paths(image)
    return image

def build_bootloaders(locked: bool = True) -> None:
    BOOT_DIR.mkdir(parents=True, exist_ok=True)
    mbr, cdboot, stub = assemble_bios()
    bios_pe = build_manager(
        "bios",
        locked,
        [
            "-C",
            "link-arg=/ENTRY:stage2_main",
            "-C",
            "link-arg=/BASE:0x200000",
            "-C",
            "link-arg=/FIXED",
        ],
    )
    struct.pack_into("<I", stub, 0x3F4, len(bios_pe))
    stage2 = bytes(stub) + bios_pe
    stage2 += bytes(-len(stage2) % 512)
    if len(stage2) > MAX_STAGE2_BYTES:
        raise ValueError(
            f"BIOS Stage 2 ({len(stage2)} bytes) exceeds {MAX_STAGE2_BYTES} byte limit"
        )
    uefi_pe = build_manager("uefi", locked)

    for target_path, content in (
        (MBR_BIN, mbr),
        (CDBOOT_BIN, cdboot),
        (STAGE2_BIN, stage2),
        (UEFI_BOOT_BIN, uefi_pe),
    ):
        tmp = target_path.with_suffix(target_path.suffix + ".tmp")
        tmp.write_bytes(content)
        tmp.replace(target_path)

    print(
        f"BOOTLOADERS  MBR {len(mbr)} B  CDBOOT {len(cdboot)} B  "
        f"STAGE2 {len(stage2):,} B  UEFI {len(uefi_pe):,} B",
        flush=True,
    )

if __name__ == "__main__":
    build_bootloaders(locked=False)
