def compact_properties(source: bytes) -> bytes:
    initial = b"#define JS_PROP_INITIAL_SIZE 2\n"
    growth = b"    new_size = max_int(count, sh->prop_size * 3 / 2);\n"
    shrink = b"    while ((new_hash_size / 2) >= new_size)\n"
    if any(source.count(key) != 1 for key in (initial, growth, shrink)):
        raise ValueError("Check property table sizing in the pinned interpreter")
    sized = b"""    uint32_t capacity = sh->prop_size;
    uint32_t increment = capacity < 6 ? 1 : capacity < 16 ? 2 : capacity / 2;
    new_size = max_int(count, capacity + increment);
"""
    minimum_buckets = b"    while (new_hash_size > 2 && (new_hash_size / 2) >= new_size)\n"
    source = source.replace(initial, b"#define JS_PROP_INITIAL_SIZE 1\n")
    return source.replace(growth, sized).replace(shrink, minimum_buckets)
