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
    replace(
        b"    filename = JS_ToCString(ctx, specifier);",
        b"""    size_t specifier_len;
    filename = JS_ToCStringLen(ctx, &specifier_len, specifier);
    if (filename && (specifier_len > 4096 || strlen(filename) != specifier_len)) {
        JS_ThrowTypeError(ctx, "Invalid module specifier");
        goto exception;
    }""",
    )
    replace(
        b"    cname = JS_AtomToCString(ctx, module_name1);",
        b"""    size_t specifier_len;
    cname = JS_AtomToCStringLen(ctx, &specifier_len, module_name1);
    if (cname && (specifier_len > 4096 || strlen(cname) != specifier_len)) {
        JS_FreeCString(ctx, cname);
        JS_FreeCString(ctx, base_cname);
        JS_ThrowTypeError(ctx, "Invalid module specifier");
        return NULL;
    }""",
    )
    return source
