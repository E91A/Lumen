def reserve_module_flag(source: bytes) -> bytes:
    unused = b"#define JS_EVAL_FLAG_UNUSED   (1 << 4)"
    flag = b"#define JS_EVAL_FLAG_DEFER_LINK (1 << 4)"
    if source.count(unused) != 1 or b"JS_EVAL_FLAG_DEFER_LINK" in source:
        raise ValueError("Check evaluation flags in the pinned module compiler")
    start = source.index(unused)
    return source[:start] + flag + source[source.index(b"\n", start) :]

def defer_module_links(source: bytes) -> bytes:
    resolve = b"""        m->func_obj = fun_obj;
        if (js_resolve_module(ctx, m) < 0)
            goto fail1;"""
    if source.count(resolve) != 1 or source.count(b"#define JS_EVAL_FLAG_DEFER_LINK ") != 1:
        raise ValueError("Check deferred resolution in the pinned module compiler")
    deferred = b"""        m->func_obj = fun_obj;
        if (!(flags & JS_EVAL_FLAG_DEFER_LINK) && js_resolve_module(ctx, m) < 0)
            goto fail1;"""
    return source.replace(resolve, deferred) + b'\n#include "runtime.h"\n'
