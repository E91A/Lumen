from pathlib import Path
import struct
import tempfile

from boot import CDBOOT_BIN, STAGE2_BIN
from guard import image_digest, verify_image
from paths import INSTALLER, OUT

BLOCK = 2048
ESP_START = 2048 * 512
ESP_BYTES = 64 * 1024 * 1024
ROOT_BLOCK = 21
CATALOG = 22
CDBOOT_BLOCK = 23
STAGE2_BLOCK = 24
STAGE2_SLOTS = 128  # 256 KiB reserved for BIOS Stage 2
BOOT = STAGE2_BLOCK + STAGE2_SLOTS
SIZE = BOOT + ESP_BYTES // BLOCK
ISO = OUT / "Lumen.iso"
DATE = bytes([126, 1, 1, 0, 0, 0, 0])


def dual(value, size):
    return value.to_bytes(size, "little") + value.to_bytes(size, "big")


def entry(name: bytes, start: int, length: int, is_directory=False) -> bytes:
    data = bytearray(33 + len(name) + (1 - len(name) % 2))
    data[0] = len(data)
    data[2:10] = dual(start, 4)
    data[10:18] = dual(length, 4)
    data[18:25] = DATE
    data[25] = 2 if is_directory else 0
    data[28:32] = dual(1, 2)
    data[32] = len(name)
    data[33 : 33 + len(name)] = name
    return bytes(data)


def descriptor(kind):
    block = bytearray(BLOCK)
    block[:7] = bytes([kind]) + b"CD001\x01"
    return block


def system_area(cdboot: bytes, stage2: bytes) -> bytearray:
    if len(cdboot) != BLOCK or cdboot[2032:2036] != b"LCDB":
        raise ValueError("Invalid BIOS El Torito CD boot image")
    stage2_blocks = (len(stage2) + BLOCK - 1) // BLOCK
    if stage2_blocks == 0 or stage2_blocks > STAGE2_SLOTS:
        raise ValueError(f"BIOS Stage 2 ({len(stage2)} bytes) exceeds ISO slot budget")

    patched_cdboot = bytearray(cdboot)
    struct.pack_into("<I", patched_cdboot, 2036, STAGE2_BLOCK)
    struct.pack_into("<H", patched_cdboot, 2040, stage2_blocks)
    struct.pack_into("<I", patched_cdboot, 2044, BOOT)

    output = bytearray(BOOT * BLOCK)

    def put(block, data):
        if len(data) > BLOCK:
            raise ValueError("ISO descriptor exceeds its block")
        output[block * BLOCK : block * BLOCK + len(data)] = data

    primary = descriptor(1)
    primary[8:40] = b"LUMEN".ljust(32)
    primary[40:72] = b"LUMEN_SETUP".ljust(32)
    primary[80:88] = dual(SIZE, 4)
    primary[120:124] = primary[124:128] = dual(1, 2)
    primary[128:132] = dual(BLOCK, 2)
    primary[132:140] = dual(10, 4)
    primary[140:144] = (19).to_bytes(4, "little")
    primary[148:152] = (20).to_bytes(4, "big")
    current = entry(b"\0", ROOT_BLOCK, BLOCK, True)
    primary[156:190] = current
    primary[190:813] = b" " * (813 - 190)
    primary[574:702] = b"LUMEN SETUP".ljust(128)
    primary[813:830] = primary[830:847] = b"2026010100000000\0"
    primary[847:864] = primary[864:881] = b"0000000000000000\0"
    primary[881] = 1
    put(16, primary)

    boot = descriptor(0)
    boot[7:39] = b"EL TORITO SPECIFICATION".ljust(32, b"\0")
    struct.pack_into("<I", boot, 71, CATALOG)
    put(17, boot)
    put(18, descriptor(255))
    for block, endian in [(19, "<"), (20, ">")]:
        put(block, struct.pack(endian + "BBIHBB", 1, 0, ROOT_BLOCK, 1, 0, 0))
    put(
        ROOT_BLOCK,
        current
        + entry(b"\1", ROOT_BLOCK, BLOCK, True)
        + entry(b"BOOT.CAT;1", CATALOG, BLOCK)
        + entry(b"CDBOOT.BIN;1", CDBOOT_BLOCK, BLOCK)
        + entry(b"STAGE2.BIN;1", STAGE2_BLOCK, len(stage2))
        + entry(b"UEFI.IMG;1", BOOT, ESP_BYTES),
    )

    # Multi-platform El Torito Boot Catalog:
    #   1) Default Entry (Platform 0x00 = x86 BIOS, No Emulation) -> CDBOOT.BIN
    #   2) Final Section Header (0x91, Platform 0xEF = UEFI) -> UEFI.IMG
    catalog = bytearray(BLOCK)
    # Validation entry (0..32)
    catalog[0:2] = bytes([1, 0x00])
    catalog[4:28] = b"LUMEN HYBRID".ljust(24)
    catalog[30:32] = bytes([0x55, 0xAA])
    checksum = (-sum(struct.unpack_from("<16H", catalog, 0))) & 65535
    struct.pack_into("<H", catalog, 28, checksum)
    # Default entry: BIOS x86 No-Emulation (32..64)
    catalog[32] = 0x88
    catalog[33] = 0x00
    struct.pack_into("<H", catalog, 38, 4)  # 4 * 512B = 2048B
    struct.pack_into("<I", catalog, 40, CDBOOT_BLOCK)
    # Section header: final section, UEFI 0xEF, 1 entry (64..96)
    catalog[64] = 0x91
    catalog[65] = 0xEF
    struct.pack_into("<H", catalog, 66, 1)
    catalog[68:96] = b"LUMEN UEFI".ljust(28, b"\0")
    # Section entry: UEFI No-Emulation -> UEFI.IMG (96..128)
    catalog[96] = 0x88
    catalog[97] = 0x00
    struct.pack_into("<H", catalog, 102, 0)
    struct.pack_into("<I", catalog, 104, BOOT)
    put(CATALOG, catalog)

    put(CDBOOT_BLOCK, patched_cdboot)
    stage2_start = STAGE2_BLOCK * BLOCK
    output[stage2_start : stage2_start + len(stage2)] = stage2
    return output


def build():
    verify_image(INSTALLER)
    cdboot = CDBOOT_BIN.read_bytes()
    stage2 = STAGE2_BIN.read_bytes()
    with INSTALLER.open("rb") as source:
        source.seek(ESP_START)
        esp = source.read(ESP_BYTES)
    if len(esp) != ESP_BYTES or esp[82:90] != b"FAT32   ":
        raise ValueError("Unexpected setup disk layout")
    with tempfile.TemporaryDirectory(dir=OUT) as work:
        path = Path(work) / ISO.name
        with path.open("xb") as file:
            file.write(system_area(cdboot, stage2))
            file.write(esp)
        if path.stat().st_size != BLOCK * SIZE:
            raise ValueError("Incorrect ISO size")
        digest = image_digest(path)

        manifest = path.with_suffix(".iso.sha256")
        manifest.write_text(digest + "\n", encoding="ascii")
        path.replace(ISO)
        manifest.replace(ISO.with_suffix(".iso.sha256"))
    print(f"{ISO.name}  SHA256 {digest}  (Hybrid BIOS + UEFI)", flush=True)


if __name__ == "__main__":
    build()
