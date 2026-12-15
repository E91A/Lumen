def add_compilation_policy(source: bytes) -> bytes:
    def replace(token, value):
        nonlocal source
        if source.count(token) != 1:
            raise ValueError(f"Check the pinned script compilation policy near {token[:52]!r}")
        source = source.replace(token, value)

    field = b"    uint8_t std_array_prototype : 1;\n"
    replace(field, field + b"    uint8_t block_string_compilation : 1;\n")
    errors = b"#define JS_ERROR_MAP(X)     \\\n"
    replace(errors, errors + b"    X(Eval, EVAL)           \\\n")
    gate = b"    if (!JS_IsString(val))\n        return js_dup(val);\n    str = JS_ToCStringLen(ctx, &len, val);"
    replace(
        gate,
        b"""    if (!JS_IsString(val))
        return js_dup(val);
    if (ctx->block_string_compilation)
        return JS_ThrowEvalError(ctx, "String compilation is blocked by the page policy");
    str = JS_ToCStringLen(ctx, &len, val);""",
    )
    entry = b"void JS_SetContextOpaque(JSContext *ctx, void *opaque)\n{"
    replace(
        entry,
        b"void web_block_compilation(JSContext *ctx)\n{\n    ctx->block_string_compilation = 1;\n}\n\n"
        + entry,
    )
    return source
