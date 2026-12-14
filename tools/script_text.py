def share_sources(source: bytes) -> bytes:
    def replace(previous, replacement, expected=1):
        nonlocal source
        if source.count(previous) != expected:
            raise ValueError(f"Check the pinned script engine near {previous[:48]!r}")
        source = source.replace(previous, replacement)

    for name in (b"JSFunctionDef", b"JSFunctionBytecode", b"JSParseState"):
        end = b"} " + name + b";"
        replace(end, b"    struct ScriptText *script_owner;\n" + end)
    replace(b"} JSParseState;", b'} JSParseState;\n#include "script_text.h"')
    replace(
        b"err = js_parse_program(s);",
        b"err = js_parse_program(s);\n    release_script_text(ctx->rt, NULL, s->script_owner);\n    s->script_owner = NULL;",
    )
    replace(
        b"js_free(ctx, ctor_fd->source);",
        b"release_script_text(ctx->rt, ctor_fd->source, ctor_fd->script_owner);\n    ctor_fd->script_owner = NULL;",
    )
    replace(
        b"js_strndup(ctx, (const char *)class_start_ptr, ctor_fd->source_len)",
        b"capture_script_text(s, ctor_fd, class_start_ptr)",
    )
    replace(
        b"js_strndup(ctx, (const char *)ptr, fd->source_len)",
        b"capture_script_text(s, fd, ptr)",
        2,
    )
    replace(
        b"js_free(ctx, fd->source);",
        b"release_script_text(ctx->rt, fd->source, fd->script_owner);",
    )
    replace(
        b"b->source = fd->source;",
        b"b->source = fd->source;\n    b->script_owner = fd->script_owner;",
    )
    replace(
        b"js_free_rt(rt, b->source);",
        b"release_script_text(rt, b->source, b->script_owner);",
    )
    return source
