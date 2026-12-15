from pathlib import Path
import struct
from machine import SIZE, create_disk
from samples import WindowsTools
from runtime_sample import compile_standard

BLOCK = 512
BASE = 2048
RESERVED = 32
FAT = 2048
START = BASE + RESERVED + 2 * FAT
END = SIZE // BLOCK

def directory(name, cluster, size=None):
    if len(name) != 11:
        raise ValueError(name)
    row = bytearray(32)
    row[:11] = name
    row[11] = 0x10 if size is None else 0x20
    struct.pack_into("<H", row, 20, cluster >> 16)
    struct.pack_into("<HI", row, 26, cluster & 0xFFFF, size or 0)
    return row

def long_name(label, alias):
    checksum = 0
    for byte in alias:
        checksum = ((checksum >> 1) + ((checksum & 1) << 7) + byte) & 255
    words = [ord(c) for c in label] + [0]
    words += [0xFFFF] * (-len(words) % 13)
    rows = bytearray()
    last = len(words) // 13
    for i in range(last, 0, -1):
        row = bytearray(32)
        row[0] = i | (0x40 if i == last else 0)
        row[11], row[13] = 15, checksum
        for offset, unit in zip(
            [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30], words[(i - 1) * 13 : i * 13]
        ):
            struct.pack_into("<H", row, offset, unit)
        rows.extend(row)
    return rows

def sample_files(gui):
    compiler = WindowsTools.locate()
    programs = (
        []
        if gui
        else [compiler.compile(name).read_bytes() for name in ("diskcalc", "disk32", "locale")]
    )
    return (
        [
            (b"COUNTER EXE", None, compile_standard(compiler, "x64", gui=True)),
            (b"COUNT32 EXE", None, compile_standard(compiler, "x86", gui=True)),
        ]
        if gui
        else [
            (b"WEEKLY~1EXE", "Weekly totals.exe", programs[0]),
            (b"FIB     EXE", None, programs[1]),
            (b"LOCALE  EXE", None, programs[2]),
            (b"READ    TXT", None, b"These programs live on the PROJECTS drive.\n"),
            (b"STDC64  EXE", None, compile_standard(compiler, "x64")),
            (b"STDC32  EXE", None, compile_standard(compiler, "x86")),
        ]
    )

def prepare(path: Path, *, gui=False, exfat=False, files=None):
    if files is None:
        files = sample_files(gui)
    create_disk(path)
    with path.open("r+b") as output:

        def sector(n, data):
            if not (0 <= n < END and len(data) <= (END - n) * BLOCK):
                raise ValueError("fixture out of bounds")
            output.seek(n * BLOCK)
            output.write(data)

        if exfat:
            from exfat_fixture import format_partition

            return format_partition(sector, BASE, END, files)

        mbr = bytearray(BLOCK)
        mbr[450] = 0x0C
        struct.pack_into("<II", mbr, 454, BASE, END - BASE)
        mbr[510:] = b"\x55\xaa"
        sector(0, mbr)
        bpb = bytearray(BLOCK)
        bpb[:11] = b"\xeb\x58\x90MSDOS5.0"
        struct.pack_into("<HBHB", bpb, 11, BLOCK, 1, RESERVED, 2)
        bpb[21] = 248
        struct.pack_into("<HHIII", bpb, 24, 63, 255, BASE, END - BASE, FAT)
        struct.pack_into("<IHH", bpb, 44, 2, 1, 6)
        bpb[64] = 0x80
        bpb[66] = 0x29
        bpb[71:90] = b"PROJECTS   FAT32   "
        bpb[510:] = b"\x55\xaa"
        sector(BASE, bpb)
        sector(BASE + 6, bpb)
        info = bytearray(BLOCK)
        info[0:4] = b"RRaA"
        info[484:488] = b"rrAa"
        info[488:496] = b"\xff" * 8
        info[510:512] = b"\x55\xaa"
        sector(BASE + 1, info)
        sector(BASE + 7, info)
        table = bytearray(FAT * BLOCK)
        struct.pack_into("<IIII", table, 0, 0x0FFFFFF8, 0x0FFFFFFF, 0x0FFFFFFF, 0x0FFFFFFF)
        sector(START, directory(b"TOOLS      ", 3))
        entries = directory(b".          ", 3) + directory(b"..         ", 0)
        labels = [long_name(label, name) if label else b"" for name, label, _ in files]
        length = len(entries) + 32 * len(files) + sum(map(len, labels))
        first = 3 + (length + BLOCK - 1) // BLOCK
        for index in range(3, first):
            following = index + 1 if index + 1 < first else 0x0FFFFFFF
            struct.pack_into("<I", table, index * 4, following)
        for number, (name, _, data) in enumerate(files):
            start = first + number
            count = (len(data) + BLOCK - 1) // BLOCK
            clusters = range(start, start + len(files) * count, len(files))
            entries.extend(labels[number])
            entries.extend(directory(name, start if count else 0, len(data)))
            for n, current in enumerate(clusters):
                following = clusters[n + 1] if n + 1 < len(clusters) else 0x0FFFFFFF
                struct.pack_into("<I", table, current * 4, following)
                sector(START + current - 2, data[n * BLOCK : (n + 1) * BLOCK])
        sector(START + 1, entries)
        sector(BASE + RESERVED, table)
        sector(BASE + RESERVED + FAT, table)
