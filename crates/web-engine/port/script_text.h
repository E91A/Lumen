#pragma once

struct ScriptText {
    size_t refs;
    char data[];
};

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
    if (total < 16384 || offset > total || length > total - offset)
        return js_strndup(s->ctx, (const char *)start, length);
    if (!s->script_owner) {
        if (total > SIZE_MAX - sizeof(struct ScriptText) - 1)
            return NULL;
        struct ScriptText *block = js_malloc(s->ctx, sizeof(*block) + total + 1);
        if (!block)
            return NULL;
        block->refs = 1;
        memcpy(block->data, s->buf_start, total);
        block->data[total] = '\0';
        s->script_owner = block;
    }
    fn->script_owner = s->script_owner;
    ++fn->script_owner->refs;
    return fn->script_owner->data + offset;
}
