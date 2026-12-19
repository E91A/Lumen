import hashlib
from pathlib import Path
import struct
import subprocess
import tempfile
import time
import zlib

from optical import ISO
from paths import INSTALLER, OUT, ROOT, TARGET
from vm import Guest


def build_mock_uefi_app(work: Path, marker: str = "CHAINLOAD_UEFI_OK") -> bytes:
    """Compiles a tiny genuine x86-64 UEFI PE32+ app that logs a marker to COM1 and powers off."""
    rs = work / "mock_os.rs"
    efi = work / "mock_os.efi"
    rs.write_text(
        "#![no_std]\n"
        "#![no_main]\n"
        "use core::arch::asm;\n"
        "#[panic_handler]\n"
        "fn panic(_: &core::panic::PanicInfo) -> ! { loop {} }\n"
        "#[no_mangle]\n"
        "pub unsafe extern \"efiapi\" fn efi_main(_img: usize, _sys: usize) -> usize {\n"
        f"    for &b in b\"{marker}\\r\\n\" {{\n"
        "        asm!(\"out dx, al\", in(\"dx\") 0x3f8u16, in(\"al\") b, options(nomem, nostack));\n"
        "    }\n"
        "    asm!(\"out dx, ax\", in(\"dx\") 0x604u16, in(\"ax\") 0x2000u16, options(nomem, nostack));\n"
        "    loop { asm!(\"cli\", \"hlt\", options(nomem, nostack)); }\n"
        "}\n",
        encoding="utf-8",
    )
    subprocess.run(
        [
            "rustc",
            "--crate-type=bin",
            "--edition=2021",
            f"--target={TARGET}",
            "-C",
            "opt-level=s",
            "-C",
            "panic=abort",
            "-o",
            str(efi),
            str(rs),
        ],
        cwd=ROOT,
        check=True,
    )
    return efi.read_bytes()


def build_mock_bios_vbr(marker: bytes = b"CHAINLOAD_BIOS_OK\r\n") -> bytes:
    """Builds a real 512-byte NTFS-styled x86 real-mode VBR that logs `marker` to COM1 and powers off."""
    vbr = bytearray(512)
    vbr[0:3] = b"\xeb\x52\x90"  # jmp short 0x54
    vbr[3:11] = b"NTFS    "
    code = bytes(
        [
            0xFA,  # cli
            0xFC,  # cld
            0x31,
            0xC0,  # xor ax, ax
            0x8E,
            0xD8,  # mov ds, ax
            0xBE,
            0x80,
            0x7C,  # mov si, 0x7c80
            0xBA,
            0xF8,
            0x03,  # mov dx, 0x03f8
            0xAC,  # 0x60: lodsb
            0x84,
            0xC0,  # test al, al
            0x74,
            0x03,  # jz 0x68
            0xEE,  # out dx, al
            0xEB,
            0xF8,  # jmp 0x60
            0xBA,
            0x04,
            0x06,  # 0x68: mov dx, 0x0604
            0xB8,
            0x00,
            0x20,  # mov ax, 0x2000
            0xEF,  # out dx, ax
            0xF4,  # 0x6f: hlt
            0xEB,
            0xFD,  # jmp 0x6f
        ]
    )
    vbr[0x54 : 0x54 + len(code)] = code
    vbr[0x80 : 0x80 + len(marker) + 1] = marker + b"\x00"
    vbr[510:512] = b"\x55\xaa"
    return bytes(vbr)


def format_fat32_esp(
    part_lba: int, sectors: int, files: dict[tuple[str, ...], bytes]
) -> bytearray:
    """Formats a minimal valid FAT32 partition containing the given 8.3 path -> bytes files."""
    reserved = 32
    fat_sectors = 1024
    base_rel = reserved + 2 * fat_sectors
    clusters = sectors - base_rel
    assert 65525 <= clusters <= fat_sectors * 128 - 2

    img = bytearray(sectors * 512)
    bpb = bytearray(512)
    bpb[0:11] = b"\xeb\x58\x90MSDOS5.0"
    struct.pack_into("<H", bpb, 11, 512)
    bpb[13] = 1
    struct.pack_into("<H", bpb, 14, reserved)
    bpb[16] = 2
    bpb[21] = 0xF8
    struct.pack_into("<H", bpb, 24, 63)
    struct.pack_into("<H", bpb, 26, 255)
    struct.pack_into("<I", bpb, 28, part_lba)
    struct.pack_into("<I", bpb, 32, sectors)
    struct.pack_into("<I", bpb, 36, fat_sectors)
    struct.pack_into("<I", bpb, 44, 2)
    struct.pack_into("<H", bpb, 48, 1)
    struct.pack_into("<H", bpb, 50, 6)
    bpb[64] = 0x80
    bpb[66] = 0x29
    bpb[67:71] = b"\x11\x22\x33\x44"
    bpb[71:90] = b"WIN_ESP    FAT32   "
    bpb[510:512] = b"\x55\xaa"

    fat = [0] * (fat_sectors * 128)
    fat[0] = 0x0FFFFFF8
    fat[1] = 0x0FFFFFFF
    fat[2] = 0x0FFFFFFF  # root dir
    next_cluster = 3

    def alloc_chain(n_clusters: int) -> int:
        nonlocal next_cluster
        first = next_cluster
        for i in range(n_clusters):
            c = first + i
            fat[c] = (c + 1) if i + 1 < n_clusters else 0x0FFFFFFF
        next_cluster += n_clusters
        return first

    def cluster_off(c: int) -> int:
        return (base_rel + (c - 2)) * 512

    def name83(s: str) -> tuple[bytes, bool]:
        base, dot, ext = s.partition(".")
        if len(base) <= 8 and len(ext) <= 3:
            return (base.upper().ljust(8) + ext.upper().ljust(3)).encode("ascii"), False
        short_base = (base.upper()[:6] + "~1").ljust(8)[:8]
        short_ext = ext.upper().ljust(3)[:3]
        return (short_base + short_ext).encode("ascii"), True

    def lfn_checksum(short: bytes) -> int:
        s = 0
        for b in short:
            s = (((s & 1) << 7) + (s >> 1) + b) & 0xFF
        return s

    def add_dirent(dir_cluster: int, orig_name: str, attr: int, cluster: int, size: int):
        short, needs_lfn = (
            (orig_name.encode("ascii"), False)
            if orig_name in (".          ", "..         ")
            else name83(orig_name)
        )
        entries_to_write: list[bytes] = []
        if needs_lfn:
            chk = lfn_checksum(short)
            chars = [ord(c) for c in orig_name] + [0x0000]
            while len(chars) % 13 != 0:
                chars.append(0xFFFF)
            chunks = [chars[i : i + 13] for i in range(0, len(chars), 13)]
            for idx in range(len(chunks), 0, -1):
                c = chunks[idx - 1]
                lfn = bytearray(32)
                lfn[0] = idx | (0x40 if idx == len(chunks) else 0)
                for j, val in enumerate(c[:5]):
                    struct.pack_into("<H", lfn, 1 + j * 2, val)
                lfn[11] = 0x0F
                lfn[13] = chk
                for j, val in enumerate(c[5:11]):
                    struct.pack_into("<H", lfn, 14 + j * 2, val)
                for j, val in enumerate(c[11:13]):
                    struct.pack_into("<H", lfn, 28 + j * 2, val)
                entries_to_write.append(bytes(lfn))
        rec = bytearray(32)
        rec[0:11] = short
        rec[11] = attr
        struct.pack_into("<H", rec, 20, (cluster >> 16) & 0xFFFF)
        struct.pack_into("<H", rec, 26, cluster & 0xFFFF)
        struct.pack_into("<I", rec, 28, size)
        entries_to_write.append(bytes(rec))

        off = cluster_off(dir_cluster)
        for slot in range(16 - len(entries_to_write) + 1):
            if img[off + slot * 32] == 0:
                for k, raw in enumerate(entries_to_write):
                    pos = off + (slot + k) * 32
                    img[pos : pos + 32] = raw
                return
        raise ValueError("Directory cluster full")

    dirs: dict[tuple[str, ...], int] = {(): 2}

    def ensure_dir(parts: tuple[str, ...]) -> int:
        if parts in dirs:
            return dirs[parts]
        parent = ensure_dir(parts[:-1])
        c = alloc_chain(1)
        add_dirent(c, ".          ", 0x10, c, 0)
        add_dirent(c, "..         ", 0x10, 0 if parent == 2 else parent, 0)
        add_dirent(parent, parts[-1], 0x10, c, 0)
        dirs[parts] = c
        return c

    for path_parts, data in files.items():
        parent = ensure_dir(path_parts[:-1])
        n = max(1, (len(data) + 511) // 512)
        c = alloc_chain(n)
        off = cluster_off(c)
        img[off : off + len(data)] = data
        add_dirent(parent, path_parts[-1], 0x20, c, len(data))

    fat_bytes = struct.pack(f"<{len(fat)}I", *fat)
    img[reserved * 512 : (reserved + fat_sectors) * 512] = fat_bytes
    img[(reserved + fat_sectors) * 512 : (reserved + 2 * fat_sectors) * 512] = fat_bytes
    img[0:512] = bpb
    img[6 * 512 : 7 * 512] = bpb
    return img


def write_gpt_disk(path: Path, total_mib: int, esp_data: bytearray, win_data: bytes) -> tuple[int, int]:
    """Creates a GPT disk with Partition 0 = ESP (64 MiB @ LBA 2048) and Partition 1 = NTFS (at LBA 133120)."""
    total_sectors = total_mib * 2048
    esp_lba = 2048
    esp_sectors = len(esp_data) // 512
    win_lba = esp_lba + esp_sectors
    win_sectors = len(win_data) // 512

    buf = bytearray(total_sectors * 512)
    # Protective MBR
    buf[447:450] = bytes([0, 2, 0])
    buf[450] = 0xEE
    buf[451:454] = bytes([0xFF, 0xFF, 0xFF])
    struct.pack_into("<II", buf, 454, 1, total_sectors - 1)
    buf[510:512] = b"\x55\xaa"

    buf[esp_lba * 512 : (esp_lba + esp_sectors) * 512] = esp_data
    buf[win_lba * 512 : (win_lba + win_sectors) * 512] = win_data

    esp_guid = bytes.fromhex("28732ac11ff8d211ba4b00a0c93ec93b")
    basic_guid = bytes.fromhex("a2a0d0ebe5b9334487c068b6b72699c7")
    table = bytearray(128 * 128)
    table[0:16] = esp_guid
    table[16:32] = bytes([0x11] * 16)
    struct.pack_into("<QQ", table, 32, esp_lba, esp_lba + esp_sectors - 1)
    table[128:144] = basic_guid
    table[144:160] = bytes([0x22] * 16)
    struct.pack_into("<QQ", table, 160, win_lba, win_lba + win_sectors - 1)

    table_crc = zlib.crc32(table) & 0xFFFFFFFF

    def hdr(this_lba: int, alt_lba: int, entries_lba: int) -> bytes:
        h = bytearray(512)
        h[0:8] = b"EFI PART"
        struct.pack_into("<II", h, 8, 0x10000, 92)
        struct.pack_into("<QQQQ", h, 24, this_lba, alt_lba, 34, total_sectors - 34)
        h[56:72] = bytes([0x33] * 16)
        struct.pack_into("<QIII", h, 72, entries_lba, 128, 128, table_crc)
        hcrc = zlib.crc32(h[:92]) & 0xFFFFFFFF
        struct.pack_into("<I", h, 16, hcrc)
        return bytes(h)

    buf[512:1024] = hdr(1, total_sectors - 1, 2)
    buf[2 * 512 : 2 * 512 + len(table)] = table
    buf[(total_sectors - 33) * 512 : (total_sectors - 33) * 512 + len(table)] = table
    buf[(total_sectors - 1) * 512 : total_sectors * 512] = hdr(
        total_sectors - 1, 1, total_sectors - 33
    )
    path.write_bytes(buf)
    return win_lba * 512, len(win_data)


def write_mbr_disk(path: Path, total_mib: int, win_vbr: bytes, win_mib: int = 40) -> tuple[int, int]:
    """Creates an MBR disk with Partition 0 = bootable NTFS (40 MiB @ LBA 2048) and free space after it."""
    total_sectors = total_mib * 2048
    win_lba = 2048
    win_sectors = win_mib * 2048
    buf = bytearray(total_sectors * 512)
    buf[446] = 0x80
    buf[446 + 4] = 0x07
    struct.pack_into("<II", buf, 446 + 8, win_lba, win_sectors)
    buf[510:512] = b"\x55\xaa"

    win_off = win_lba * 512
    buf[win_off : win_off + 512] = win_vbr
    # Deterministic sentinel data inside existing OS partition
    for i in range(1, 32):
        buf[win_off + i * 4096 : win_off + i * 4096 + 16] = f"WIN_SECTOR_{i:04d}!".encode("ascii")
    path.write_bytes(buf)
    return win_off, win_sectors * 512


def test_uefi_and_bios_live_and_iso():
    # 1. UEFI Hybrid ISO boot + boot menu -> select "Lumen (Try without installing)" directly!
    with Guest(image=ISO, firmware="uefi", sound="off") as g:
        g.wait("BOOT menu firmware=UEFI", timeout=60)
        time.sleep(0.3)
        g.capture("bootmenu-uefi")
        g.key("down")  # Highlight "Lumen (Try without installing)"
        g.key("ret")
        g.wait("UEFI mode=Setup verified=true", timeout=60)
        g.wait("SETUP live", timeout=60)
        g.wait("DESKTOP ready", timeout=90)
    print("PASS  UEFI hybrid ISO boot menu -> direct Live desktop", flush=True)

    # 2. Legacy BIOS disk boot + boot menu -> auto-timeout -> Setup -> Live -> Desktop!
    with Guest(image=INSTALLER, firmware="bios", sound="off") as g:
        g.wait("LUMEN boot x86_64 firmware=BIOS", timeout=40)
        g.wait("BOOT menu firmware=BIOS", timeout=40)
        time.sleep(0.3)
        g.capture("bootmenu-bios")
        g.wait("BIOS mode=Setup verified=true", timeout=60)
        g.wait("KERNEL firmware=Bios", timeout=60)
        g.wait("SETUP page=Welcome", timeout=90)
        g.key("down")
        g.key("ret")
        g.wait("SETUP live", timeout=30)
        g.wait("DESKTOP ready", timeout=90)
        time.sleep(1.0)
        g.capture("desktop-bios")
    print("PASS  Legacy BIOS disk boot -> VBE menu -> Lumen desktop", flush=True)

    # 3. Legacy BIOS Hybrid El Torito ISO boot -> Safe graphics entry!
    with Guest(image=ISO, firmware="bios", sound="off") as g:
        g.wait("LUMEN boot x86_64 firmware=BIOS", timeout=40)
        g.wait("BOOT menu firmware=BIOS", timeout=40)
        g.key("down")
        g.key("down")  # "Lumen (Safe graphics)"
        g.key("ret")
        g.wait("BIOS mode=Setup verified=true", timeout=60)
        g.wait("KERNEL firmware=Bios", timeout=60)
        g.wait("Safe linear framebuffer", timeout=60)
        g.wait("SETUP page=Welcome", timeout=90)
    print("PASS  Legacy BIOS hybrid El Torito ISO -> Safe graphics mode", flush=True)


def test_multidisk_chainloading():
    with tempfile.TemporaryDirectory(dir=OUT) as work:
        work_path = Path(work)

        # BIOS multi-disk chainloading
        other_bios = work_path / "other-bios.img"
        write_mbr_disk(other_bios, 80, build_mock_bios_vbr(), win_mib=40)
        with Guest(image=INSTALLER, extra_disks=(other_bios,), firmware="bios", sound="off") as g:
            g.wait("BOOT menu firmware=BIOS", timeout=40)
            # Entries: 0=Setup, 1=Live, 2=Safe, 3=Windows
            g.key("down")
            g.key("down")
            g.key("down")
            g.key("ret")
            g.wait("BOOT chainload bios=", timeout=20)
            g.wait("CHAINLOAD_BIOS_OK", timeout=20)
        print("PASS  Multi-disk Legacy BIOS boot menu -> real-mode OS VBR chainload", flush=True)

        # UEFI multi-disk chainloading
        other_uefi = work_path / "other-uefi.img"
        mock_efi = build_mock_uefi_app(work_path, "CHAINLOAD_UEFI_OK")
        esp = format_fat32_esp(
            2048,
            64 * 2048,
            {("EFI", "MICROSOFT", "BOOT", "BOOTMGFW.EFI"): mock_efi},
        )
        write_gpt_disk(other_uefi, 110, esp, bytes(32 * 1024 * 1024))
        with Guest(image=INSTALLER, extra_disks=(other_uefi,), firmware="uefi", sound="off") as g:
            g.wait("BOOT menu firmware=UEFI", timeout=60)
            # Entries: 0=Setup, 1=Live, 2=Safe, 3=Windows Boot Manager
            g.key("down")
            g.key("down")
            g.key("down")
            g.key("ret")
            g.wait("BOOT chainload uefi=\\EFI\\Microsoft\\Boot\\bootmgfw.efi", timeout=20)
            g.wait("CHAINLOAD_UEFI_OK", timeout=20)
        print("PASS  Multi-disk UEFI boot menu -> Windows Boot Manager chainload", flush=True)


def test_same_disk_dual_boot_gpt_and_mbr():
    passphrase = "dual boot secret words"
    with tempfile.TemporaryDirectory(dir=OUT) as work:
        work_path = Path(work)

        # --- Same-disk Dual Boot GPT (bootable under BOTH UEFI and BIOS + chainload!) ---
        gpt_disk = work_path / "dual-gpt.img"
        mock_win_efi = build_mock_uefi_app(work_path, "CHAINLOAD_GPT_WIN_OK")
        mock_prev_efi = build_mock_uefi_app(work_path, "CHAINLOAD_PREV_EFI_OK")
        esp = format_fat32_esp(
            2048,
            64 * 2048,
            {
                ("EFI", "MICROSOFT", "BOOT", "BOOTMGFW.EFI"): mock_win_efi,
                ("EFI", "BOOT", "BOOTX64.EFI"): mock_prev_efi,
            },
        )
        win_data = bytearray(40 * 1024 * 1024)
        win_data[0:11] = b"\xeb\x52\x90NTFS    "
        win_data[510:512] = b"\x55\xaa"
        win_data[8192:8208] = b"PRESERVED_WIN_NT"
        win_off, win_len = write_gpt_disk(gpt_disk, 200, esp, bytes(win_data))
        win_sha_before = hashlib.sha256(win_data).hexdigest()

        # Install Lumen alongside existing Windows GPT partitions!
        with Guest(
            image=ISO, system=gpt_disk, system_size=None, firmware="uefi", sound="off"
        ) as g:
            g.wait("BOOT menu firmware=UEFI", timeout=60)
            g.key("ret")  # Lumen Setup
            g.wait("SETUP page=Welcome", timeout=120)
            g.key("ret")
            g.wait("SETUP page=Choose", timeout=60)
            if "SETUP candidates=1" not in g.log() or "DualBootGpt" not in g.log():
                raise AssertionError(f"Expected DualBootGpt candidate:\n{g.log()[-1400:]}")
            g.key("ret")
            g.wait("SETUP page=Confirm", timeout=30)
            g.type_text("install\n")
            g.wait("SETUP page=Complete", timeout=240)
            g.wait("layout=DualGpt", timeout=15)
            g.key("down")
            g.key("ret")
            g.wait("SETUP page=Power", timeout=20)
            g.key("tab")
            g.key("ret")
            if g.process.wait(timeout=25) != 0:
                raise AssertionError("Dual-boot GPT install did not shut down cleanly")

        with gpt_disk.open("rb") as f:
            f.seek(win_off)
            win_sha_after = hashlib.sha256(f.read(win_len)).hexdigest()
        if win_sha_after != win_sha_before:
            raise AssertionError("Existing Windows NTFS partition was modified during GPT dual-boot install!")

        # Reboot ONLY gpt_disk under UEFI -> create encrypted profile!
        with Guest(
            image=None, system=gpt_disk, system_size=None, firmware="uefi", sound="off"
        ) as g:
            g.wait("BOOT menu firmware=UEFI", timeout=60)
            g.key("ret")  # Boot Lumen
            g.wait("UEFI mode=Installed verified=true", timeout=60)
            g.wait("SETUP page=Create", timeout=120)
            g.type_text(passphrase + "\n")
            g.wait("SETUP page=Repeat", timeout=30)
            g.type_text(passphrase + "\n")
            g.wait("DESKTOP ready", timeout=180)
            g.wait("PROFILE encrypted=true", timeout=20)

        # Reboot ONLY gpt_disk under UEFI -> chainload Windows Boot Manager!
        with Guest(
            image=None, system=gpt_disk, system_size=None, firmware="uefi", sound="off"
        ) as g:
            g.wait("BOOT menu firmware=UEFI", timeout=60)
            # Entries: 0=Lumen, 1=Lumen Safe, 2=Windows Boot Manager, 3=Previous OS Bootloader
            g.key("down")
            g.key("down")
            g.key("ret")
            g.wait("CHAINLOAD_GPT_WIN_OK", timeout=25)

        # Reboot THE EXACT SAME dual-boot GPT disk under Legacy BIOS -> unlocks the SAME encrypted profile!
        with Guest(
            image=None, system=gpt_disk, system_size=None, firmware="bios", sound="off"
        ) as g:
            g.wait("BOOT menu firmware=BIOS", timeout=40)
            g.key("ret")  # Boot Lumen under BIOS!
            g.wait("BIOS mode=Installed verified=true", timeout=60)
            g.wait("KERNEL firmware=Bios", timeout=60)
            g.wait("SETUP page=Unlock", timeout=120)
            g.type_text(passphrase + "\n")
            g.wait("DESKTOP ready", timeout=180)
        print(
            "PASS  Same-disk GPT dual-boot: non-destructive install, UEFI+BIOS cross-boot, and Windows chainload",
            flush=True,
        )

        # --- Same-disk Dual Boot MBR (BIOS boot + Windows VBR chainload!) ---
        mbr_disk = work_path / "dual-mbr.img"
        win_vbr = build_mock_bios_vbr(b"CHAINLOAD_MBR_WIN_OK\r\n")
        mbr_win_off, mbr_win_len = write_mbr_disk(mbr_disk, 160, win_vbr, win_mib=40)
        with mbr_disk.open("rb") as f:
            f.seek(mbr_win_off)
            mbr_win_before = hashlib.sha256(f.read(mbr_win_len)).hexdigest()

        with Guest(
            image=ISO, system=mbr_disk, system_size=None, firmware="bios", sound="off"
        ) as g:
            g.wait("BOOT menu firmware=BIOS", timeout=40)
            g.key("ret")  # Lumen Setup
            g.wait("SETUP page=Welcome", timeout=120)
            g.key("ret")
            g.wait("SETUP page=Choose", timeout=60)
            if "SETUP candidates=1" not in g.log() or "DualBootMbr" not in g.log():
                raise AssertionError(f"Expected DualBootMbr candidate:\n{g.log()[-1400:]}")
            g.key("ret")
            g.wait("SETUP page=Confirm", timeout=30)
            g.type_text("install\n")
            g.wait("SETUP page=Complete", timeout=240)
            g.wait("layout=DualMbr", timeout=15)
            g.key("down")
            g.key("ret")
            g.wait("SETUP page=Power", timeout=20)
            g.key("tab")
            g.key("ret")
            if g.process.wait(timeout=25) != 0:
                raise AssertionError("Dual-boot MBR install did not shut down cleanly")

        with mbr_disk.open("rb") as f:
            f.seek(mbr_win_off)
            mbr_win_after = hashlib.sha256(f.read(mbr_win_len)).hexdigest()
        if mbr_win_after != mbr_win_before:
            raise AssertionError("Existing Windows NTFS partition was modified during MBR dual-boot install!")

        # Reboot ONLY mbr_disk under Legacy BIOS -> boot installed Lumen!
        with Guest(
            image=None, system=mbr_disk, system_size=None, firmware="bios", sound="off"
        ) as g:
            g.wait("BOOT menu firmware=BIOS", timeout=40)
            g.key("ret")
            g.wait("BIOS mode=Installed verified=true", timeout=60)
            g.wait("SETUP page=Create", timeout=120)

        # Reboot ONLY mbr_disk under Legacy BIOS -> chainload Windows VBR!
        with Guest(
            image=None, system=mbr_disk, system_size=None, firmware="bios", sound="off"
        ) as g:
            g.wait("BOOT menu firmware=BIOS", timeout=40)
            # Entries: 0=Lumen, 1=Lumen Safe, 2=Windows
            g.key("down")
            g.key("down")
            g.key("ret")
            g.wait("CHAINLOAD_MBR_WIN_OK", timeout=25)
        print(
            "PASS  Same-disk MBR dual-boot: non-destructive install, BIOS boot, and Windows VBR chainload",
            flush=True,
        )


if __name__ == "__main__":
    test_uefi_and_bios_live_and_iso()
    test_multidisk_chainloading()
    test_same_disk_dual_boot_gpt_and_mbr()
