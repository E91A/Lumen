import struct

RECORD = struct.Struct("<IHbbBB")

CLOCK_FACE = 21
CLOCK_GLYPHS = "0123456789:-? "
COMPRESSED = 1 << 31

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

def pack_mask(data, width):
    packed = bytearray()
    for row in range(0, len(data), width):
        x = row
        end = row + width
        start = len(packed)
        packed.append(0)
        while x < end:
            value = data[x]
            stop = x + 1
            if value in (0, 255):
                while stop < min(end, x + 64) and data[stop] == value:
                    stop += 1
                packed.append((128 if value == 0 else 192) + stop - x - 1)
            else:
                while stop < min(end, x + 128) and data[stop] not in (0, 255):
                    stop += 1
                packed.append(stop - x - 1)
                packed.extend(data[x:stop])
            x = stop
        packed[start] = len(packed) - start - 1
    return packed

def unpack_mask(packed):
    result = bytearray()
    index = 0
    while index < len(packed):
        end = index + 1 + packed[index]
        index += 1
        while index < end:
            token = packed[index]
            index += 1
            if token < 128:
                result.extend(packed[index : index + token + 1])
                index += token + 1
            else:
                result.extend(bytes([0 if token < 192 else 255]) * (1 + (token & 63)))
        if index != end:
            raise ValueError("Invalid glyph row")
    return result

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
                key = (w, data)
                if key not in offsets:
                    packed = pack_mask(data, w) if w >= 16 else data
                    if len(packed) * 5 < len(data) * 4:
                        if unpack_mask(packed) != data:
                            raise ValueError("Packed glyph coverage changed")
                        offsets[key] = COMPRESSED | len(masks)
                        masks.extend(packed)
                    else:
                        offsets[key] = len(masks)
                        masks.extend(data)
                advance = round(font.getlength(char) * 64)
                known[char] = RECORD.pack(offsets[key], advance, left + dx, top + dy, w, h)
            records.extend(known[char])
    return bytes(records + masks)
