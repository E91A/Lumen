import struct

BLOCK = 512
FAT = 32
FAT_SECTORS = 256
HEAP = 512
SPC = 8
CLUSTER = BLOCK * SPC

def checksum(data, bits, skip=()):
    result = 0
    mask = (1 << bits) - 1
    for pos, byte in enumerate(data):
        if pos not in skip:
            result = ((result >> 1) + ((result & 1) << (bits - 1)) + byte) & mask
    return result

def entry(name, first, length, *, folder=False, linear=True):
    encoded = name.encode("utf-16le")
    parts = (len(encoded) + 29) // 30
    rows = bytearray((2 + parts) * 32)
    rows[:2] = bytes([0x85, 1 + parts])
    rows[4] = 0x10 if folder else 0x20
    rows[32:36] = bytes([0xC0, 3 if linear else 1, 0, len(encoded) // 2])
    struct.pack_into("<H", rows, 36, checksum(name.upper().encode("utf-16le"), 16))
    struct.pack_into("<Q", rows, 40, length)
    struct.pack_into("<IQ", rows, 52, first, length)
    for i in range(parts):
        start = 64 + i * 32
        rows[start] = 0xC1
        segment = encoded[i * 30 : (i + 1) * 30]
        rows[start + 2 : start + 2 + len(segment)] = segment
    struct.pack_into("<H", rows, 2, checksum(rows, 16, (2, 3)))
    return rows

def format_partition(sector, base, end, files):
    clusters = (end - base - HEAP) // SPC
    bits = bytearray((clusters + 7) // 8)
    if len(bits) > CLUSTER or clusters + 2 > FAT_SECTORS * 128:
        raise ValueError("Unexpected test disk size")
    mbr = bytearray(BLOCK)
    mbr[450] = 7
    struct.pack_into("<II", mbr, 454, base, end - base)
    mbr[510:] = b"\x55\xaa"
    sector(0, mbr)
    boot = bytearray(11 * BLOCK)
    boot[:11] = b"\xeb\x76\x90EXFAT   "
    struct.pack_into(
        "<QQIIIIIIHH",
        boot,
        64,
        base,
        end - base,
        FAT,
        FAT_SECTORS,
        HEAP,
        clusters,
        4,
        0xF1170A26,
        0x100,
        0,
    )
    boot[108:113] = bytes([9, 3, 1, 0x80, 255])
    for n in range(1, 10):
        boot[n * BLOCK - 2 : n * BLOCK] = b"\x55\xaa"
    boot.extend(struct.pack("<I", checksum(boot, 32, (106, 107, 112))) * 128)
    sector(base, boot)
    sector(base + 12, boot)
    table = bytearray(FAT_SECTORS * BLOCK)
    struct.pack_into("<II", table, 0, 0xFFFFFFF8, 0xFFFFFFFF)

    def allocate(ids, data, linear=False):
        for number, current in enumerate(ids):
            pos = current - 2
            mask = 1 << (pos % 8)
            if pos < 0 or pos >= clusters or bits[pos // 8] & mask:
                raise ValueError("Bad fixture allocation")
            bits[pos // 8] |= mask
            if not linear:
                following = ids[number + 1] if number + 1 < len(ids) else 0xFFFFFFFF
                struct.pack_into("<I", table, current * 4, following)
            sector(base + HEAP + pos * SPC, data[number * CLUSTER : (number + 1) * CLUSTER])

    upper = "".join(chr(n).upper() for n in range(128)).encode("utf-16le")
    upper += struct.pack("<HH", 0xFFFF, 0xFF80)
    allocate([3], upper)
    root = bytearray(96)
    root[0], root[32], root[64:66] = 0x81, 0x82, b"\x83\x08"
    root[66:82] = "PROJECTS".encode("utf-16le")
    struct.pack_into("<IQ", root, 20, 2, len(bits))
    struct.pack_into("<I", root, 36, checksum(upper, 32))
    struct.pack_into("<IQ", root, 52, 3, len(upper))
    root.extend(entry("TOOLS", 5, CLUSTER, folder=True))
    allocate([4], root)

    contents = bytearray((b"\x05" + bytes(31)) * 15)
    next_id = 6
    for i, (short, label, data) in enumerate(files):
        name = label or (short[:8].rstrip() + b"." + short[8:]).decode("ascii")
        count = (len(data) + CLUSTER - 1) // CLUSTER
        linear = i % 2 == 1
        step = 1 if linear else 2
        ids = range(next_id, next_id + count * step, step)
        contents.extend(entry(name, ids[0], len(data), linear=linear))
        allocate(ids, data, linear)
        next_id += count * step
    if len(contents) > CLUSTER:
        raise ValueError("Test directory overflow")
    allocate([5], contents, linear=True)
    allocate([2], bits)
    sector(base + FAT, table)
