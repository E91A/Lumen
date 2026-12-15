from hashlib import sha256
from html.entities import html5

TABLE_SHA256 = "e4cf980f466b1d73f4f85c68eb0bc7073215328b4ddefdaa1efc658b888dc353"

def table(kind, name, data):
    lines = [f"static const {kind} {name}[] = {{"]
    for i in range(0, len(data), 24):
        lines.append("    " + ", ".join(str(x) for x in data[i : i + 24]) + ",")
    return "\n".join([*lines, "};", ""])

def build_references(directory):
    entries = sorted(html5.items())
    snapshot = "".join(f"{key}={value}\x00" for key, value in entries)
    if sha256(snapshot.encode("utf-8")).hexdigest() != TABLE_SHA256:
        raise ValueError("Check the updated HTML character table before rebuilding")
    offsets = [0]
    records = bytearray()
    for name, value in entries:
        key = name.encode("ascii")
        if not 2 <= len(key) <= 32 or (not name.endswith(";") and len(key) > 6):
            raise ValueError(f"Unexpected HTML character name {name}")
        records.append(len(key))
        records.extend(key)
        records.extend(value.encode("utf-8"))
        offsets.append(len(records))
    if len(records) > 65535:
        raise ValueError("HTML character table exceeds 16-bit offsets")
    data = table("uint16_t", "reference_offsets", offsets) + table(
        "uint8_t", "reference_data", records
    )
    (directory / "reference_data.h").write_text(data, encoding="ascii")
