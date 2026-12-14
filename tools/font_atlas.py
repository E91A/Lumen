import struct

RECORD = struct.Struct("<IHbbBB")

CLOCK_FACE = 15
CLOCK_GLYPHS = "0123456789:-? "

def trim(data: bytes, width, height):
    if not any(data):
        return 0, 0, 0, 0, b""
    rows = [data[i * width : (i + 1) * width] for i in range(height)]
    nonzero = [i for i, row in enumerate(rows) if any(row)]
    x1 = min(width - len(rows[y].lstrip(b"\0")) for y in nonzero)
    x2 = max(len(rows[y].rstrip(b"\0")) for y in nonzero)
    y1, y2 = nonzero[0], nonzero[-1] + 1
    packed = b"".join(row[x1:x2] for row in rows[y1:y2])
    return x1, y1, x2 - x1, y2 - y1, packed

def encode(fonts, alphabet) -> bytes:
    records, masks = bytearray(), bytearray()
    offsets = {}
    for i, font in enumerate(fonts):
        known = {}
        for original in alphabet:
            char = "?" if i == CLOCK_FACE and original not in CLOCK_GLYPHS else original
            if char not in known:
                mask, (left, top) = font.getmask2(char, mode="L", anchor="ls")
                dx, dy, w, h, data = trim(bytes(mask), *mask.size)

                width, height = mask.size
                restored = bytearray(width * height)
                for row in range(h):
                    start = (dy + row) * width + dx
                    restored[start : start + w] = data[row * w : (row + 1) * w]
                if restored != bytes(mask):
                    raise ValueError(f"Glyph coverage changed for face {i} and {char!r}")
                if data not in offsets:
                    offsets[data] = len(masks)
                    masks.extend(data)
                advance = round(font.getlength(char) * 64)
                known[char] = RECORD.pack(offsets[data], advance, left + dx, top + dy, w, h)
            records.extend(known[char])
    return bytes(records + masks)
