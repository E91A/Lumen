#pragma once

typedef int (*ScriptReader)(const uint8_t *, size_t, size_t, uint8_t *, size_t);

struct ScriptText {
    size_t refs;
    size_t packed;
    ScriptReader read;
    char data[];
};

struct ScriptInput {
    const char *raw;
    size_t length;
    const uint8_t *body;
    size_t bytes;
    ScriptReader read;
};

static struct ScriptInput script_input;

JSValue eval_packed(JSContext *ctx, const char *raw, size_t size, const uint8_t *body, size_t len,
                    ScriptReader read, const char *name) {
    const struct ScriptInput previous = script_input;
    const struct ScriptInput current = {raw, size, body, len, read};
    script_input = current;
    JSValue result = JS_Eval(ctx, raw, size, name, JS_EVAL_TYPE_GLOBAL);
    script_input = previous;
    return result;
}

static void release_script_text(JSRuntime *rt, char *text, struct ScriptText *owner) {
    if (!owner) {
        js_free_rt(rt, text);
    } else if (--owner->refs == 0) {
        js_free_rt(rt, owner);
    }
}

static char *capture_script_text(JSParseState *s, JSFunctionDef *fn, const uint8_t *start) {
    const size_t total = (size_t)(s->buf_end - s->buf_start);
    const size_t length = (size_t)fn->source_len;
    const size_t offset = (uintptr_t)start - (uintptr_t)s->buf_start;
    if (total < 16384 || total > UINT32_MAX || offset > total || length > total - offset)
        return js_strndup(s->ctx, (const char *)start, length);
    if (!s->script_owner) {
        const int packed = script_input.read && script_input.raw == (const char *)s->buf_start &&
                           total == script_input.length && script_input.bytes &&
                           script_input.bytes < total;
        const size_t size = packed ? script_input.bytes : total;
        if (size > SIZE_MAX - sizeof(struct ScriptText) - 1)
            return NULL;
        struct ScriptText *block = js_malloc(s->ctx, sizeof(*block) + size + 1);
        if (!block)
            return NULL;
        block->refs = 1;
        block->packed = packed ? size : 0;
        block->read = packed ? script_input.read : NULL;
        memcpy(block->data, packed ? script_input.body : s->buf_start, size);
        block->data[size] = '\0';
        s->script_owner = block;
    }
    fn->script_owner = s->script_owner;
    fn->script_offset = (uint32_t)offset;
    ++fn->script_owner->refs;
    if (fn->script_owner->packed)
        return (char *)start;
    return fn->script_owner->data + offset;
}

static JSValue archived_text(JSContext *ctx, const JSFunctionBytecode *fn) {
    const struct ScriptText *text = fn->script_owner;
    if (fn->source_len <= 0)
        return JS_NewStringLen(ctx, "", 0);
    size_t len = (size_t)fn->source_len;
    char *result = js_malloc(ctx, len);
    if (!result)
        return JS_EXCEPTION;
    int valid = text->read((const uint8_t *)text->data, text->packed, fn->script_offset,
                           (uint8_t *)result, len);
    JSValue str = valid ? JS_NewStringLen(ctx, result, len)
                        : JS_ThrowInternalError(ctx, "Unreadable script source");
    js_free(ctx, result);
    return str;
}
