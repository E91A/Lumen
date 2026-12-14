import gzip
import hashlib
from pathlib import Path
import struct
import font_atlas

SOURCE = "unifont-17.0.05.hex.gz"
DIGEST = "2ae5311c8e123e9e85f5331cd012aa99757071df23243f1487fdbf8f3acd86be"
EXTENDED = [(0x100, 0x250), (0x370, 0x500), (0x1E00, 0x2070), (0x20A0, 0x2150)]

def bitmap(path: Path, dest: Path):
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != DIGEST:
        raise ValueError(f"{path.name} does not match the pinned glyph source")
    out = bytearray()
    position = 0
    for line in gzip.decompress(data).decode("ascii").splitlines():
        if position == 0xD800:
            position = 0xF900
        key, value = line.split(":")
        if int(key, 16) != position:
            raise ValueError(f"Unexpected font key at U+{position:04X}")
        position += 1
        if position <= 256:
            continue
        rows = bytes.fromhex(value)
        if len(rows) not in (16, 32):
            raise ValueError(f"Invalid bitmap size at U+{key}")
        out.append(len(rows))
        out.extend(rows if len(rows) == 16 else rows[::2] + rows[1::2])
    if position != 0xFFFE:
        raise ValueError("Incomplete font")
    (dest / "unicode.raw").write_bytes(out)

def extended(font, dest: Path):
    missing = bytes(font.getmask(chr(0x10FFFF)))
    metrics, records, masks = bytearray(), bytearray(), bytearray()
    for lo, hi in EXTENDED:
        for code in range(lo, hi):
            c = chr(code)
            mask, (left, top) = font.getmask2(c, mode="L", anchor="ls")
            pixels = bytes(mask)
            advance = round(font.getlength(c) * 64)
            if pixels == missing or not advance:
                advance = 0
                pixels = b""
            dx, dy, w, h, data = font_atlas.trim(pixels, *mask.size)
            metrics.extend(struct.pack("<H", advance))
            records.extend(struct.pack("<IbbBB", len(masks), left + dx, top + dy, w, h))

            for i in range(0, len(data), 2):
                a = (data[i] + 8) // 17
                b = (data[i + 1] + 8) // 17 if i + 1 < len(data) else 0
                masks.append(a | (b << 4))
    (dest / "extended.bin").write_bytes(records + masks)
    (dest / "metrics.bin").write_bytes(metrics)
