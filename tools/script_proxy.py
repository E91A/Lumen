def preserve_proxy_accessors(source: bytes) -> bytes:
    start = source.index(b"static int js_proxy_get_own_property(")
    end = source.index(b"\n}", start)
    check = b"""        res = js_obj_to_desc(ctx, &result_desc, trap_result_obj);
        JS_FreeValue(ctx, trap_result_obj);
        if (res < 0)
            return -1;
"""
    if source[start:end].count(check) != 1 or source.count(check) != 1:
        raise ValueError("Check proxy descriptor completion in the pinned interpreter")
    complete = b"""        if (result_desc.flags & (JS_PROP_HAS_GET | JS_PROP_HAS_SET))
            result_desc.flags |= JS_PROP_GETSET;
"""
    return source.replace(check, check + complete)
