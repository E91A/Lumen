import json
import os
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

MAX_STAGE2_BYTES = 256 * 1024  # 512 sectors (BIOS Boot Partition LBA 34..545)


def extract_coff_section(obj_bytes: bytes, section_name: bytes) -> bytes:
    """Extracts a relocation-free flat section from a COFF x86-64 .obj produced by rustc."""
    if len(obj_bytes) < 20:
        raise ValueError("COFF object too small")
    machine, num_sections, _, _, _, opt_hdr_size, _ = struct.unpack_from("<HHIIIHH", obj_bytes, 0)
    if machine != 0x8664:
        raise ValueError(f"Unexpected COFF machine 0x{machine:04x}")
    sec_off = 20 + opt_hdr_size
    for i in range(num_sections):
        at = sec_off + i * 40
        name, _vsize, _va, raw_size, raw_ptr, _rel_ptr, _ln_ptr, num_rel, _num_ln, _chars = (
            struct.unpack_from("<8sIIIIIIHHI", obj_bytes, at)
        )
        if name.rstrip(b"\0") == section_name:
            if num_rel != 0:
                raise ValueError(
                    f"Section {section_name!r} has {num_rel} unresolved COFF relocations"
                )
            return obj_bytes[raw_ptr : raw_ptr + raw_size]
    raise ValueError(f"Section {section_name!r} not found in COFF object")


def assemble_flat(asm_path: Path, expected_size: int) -> bytes:
    """Assembles a standalone .S file into a flat binary using rustc's integrated LLVM assembler."""
    source = asm_path.read_text(encoding="utf-8")
    with tempfile.TemporaryDirectory(dir=OUT) as temp:
        work = Path(temp)
        rs = work / "asm.rs"
        obj = work / "asm.obj"
        # Embed raw assembly source cleanly via include_str!
        asm_literal = json.dumps(str(asm_path.resolve()))
        rs.write_text(
            "#![no_std]\n"
            "#![no_main]\n"
            "use core::arch::global_asm;\n"
            "#[panic_handler]\n"
            "fn panic(_: &core::panic::PanicInfo) -> ! { loop {} }\n"
            f"global_asm!(include_str!({asm_literal}), options(att_syntax));\n",
            encoding="utf-8",
        )
        subprocess.run(
            [
                "rustc",
                "--crate-type=lib",
                "--edition=2021",
                f"--target={TARGET}",
                "--emit=obj",
                "-o",
                str(obj),
                str(rs),
            ],
            cwd=ROOT,
            check=True,
        )
        raw = extract_coff_section(obj.read_bytes(), b".lboot")
    if len(raw) != expected_size:
        raise ValueError(f"{asm_path.name} assembled to {len(raw)} bytes, expected {expected_size}")
    return raw


def remap_rustflags(extra: list[str] = ()) -> list[str]:
    cargo = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")).resolve()
    flags = []
    for path, replacement in ((cargo, "/cargo"), (ROOT.resolve(), "/lumen")):
        for prefix in sorted({str(path), path.as_posix()}):
            flags.append(f"--remap-path-prefix={prefix}={replacement}")
    flags.extend(extra)
    return ["--config", f"target.{TARGET}.rustflags={json.dumps(flags, ensure_ascii=False)}"]


def build_bootloaders(locked: bool = True) -> None:
    OUT.mkdir(exist_ok=True)
    BOOT_DIR.mkdir(exist_ok=True)
    asm_dir = ROOT / "crates/boot-bios/asm"

    mbr = assemble_flat(asm_dir / "mbr.S", 440)
    if mbr[426:428] != b"LB" or mbr[438:440] != b"LM":
        raise ValueError("Invalid MBR descriptor markers")

    cdboot = assemble_flat(asm_dir / "cdboot.S", 2048)
    if cdboot[2032:2036] != b"LCDB":
        raise ValueError("Invalid El Torito CD boot descriptor marker")

    stub = bytearray(assemble_flat(asm_dir / "stub.S", 4096))
    if stub[0x3F0:0x3F4] != b"LBS2":
        raise ValueError("Invalid Stage 2 stub header marker")

    lock_flag = ["--locked"] if locked else []

    # Build Legacy BIOS Stage 2 Rust PE32+ fixed at 0x200000
    bios_flags = remap_rustflags(
        [
            "-C",
            "link-arg=/ENTRY:stage2_main",
            "-C",
            "link-arg=/BASE:0x200000",
            "-C",
            "link-arg=/FIXED",
        ]
    )
    subprocess.run(
        [
            "cargo",
            "build",
            "--manifest-path",
            "crates/boot-bios/Cargo.toml",
            "--target-dir",
            "target/boot",
            *bios_flags,
            "--release",
            "--offline",
            *lock_flag,
            "--target",
            TARGET,
        ],
        cwd=ROOT,
        check=True,
    )
    bios_pe = (ROOT / "target/boot" / TARGET / "release/lumen-boot-bios.efi").read_bytes()
    check_paths(bios_pe)

    struct.pack_into("<I", stub, 0x3F4, len(bios_pe))
    stage2 = bytes(stub) + bios_pe
    pad = (-len(stage2)) % 512
    stage2 += b"\x00" * pad
    if len(stage2) > MAX_STAGE2_BYTES:
        raise ValueError(f"BIOS Stage 2 ({len(stage2)} bytes) exceeds {MAX_STAGE2_BYTES} byte limit")

    # Build UEFI Boot Manager
    subprocess.run(
        [
            "cargo",
            "build",
            "--manifest-path",
            "crates/boot-uefi/Cargo.toml",
            "--target-dir",
            "target/boot",
            *path_flags(TARGET),
            "--release",
            "--offline",
            *lock_flag,
            "--target",
            TARGET,
        ],
        cwd=ROOT,
        check=True,
    )
    uefi_pe = (ROOT / "target/boot" / TARGET / "release/lumen-boot-uefi.efi").read_bytes()
    check_paths(uefi_pe)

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
