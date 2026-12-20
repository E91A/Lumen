#include "worker_messages.h"

#define MESSAGE_LIMIT (64u * 1024u)

static uint8_t *encode(JSContext *ctx, JSValueConst data, size_t *size, size_t limit) {
    uint8_t *bytes = JS_WriteObject(ctx, size, data, JS_WRITE_OBJ_REFERENCE);
    if (!bytes) {
        JS_FreeValue(ctx, JS_GetException(ctx));
        return NULL;
    }
    if (*size > limit) {
        js_free(ctx, bytes);
        return NULL;
    }
    return bytes;
}

int worker_queue(JSContext *ctx, WorkerMessages *messages, JSValueConst data) {
    if (messages->count == WORKER_MAILBOX)
        return 0;
    size_t length;
    uint8_t *bytes = encode(ctx, data, &length, MESSAGE_LIMIT - messages->total);
    if (!bytes)
        return 0;
    if (messages->count == WORKER_MAILBOX || length > MESSAGE_LIMIT - messages->total) {
        js_free(ctx, bytes);
        return 0;
    }
    WorkerMessage *target = &messages->queued[messages->count++];
    target->bytes = bytes;
    target->size = length;
    messages->total += length;
    return 1;
}

JSValue worker_receive(JSContext *ctx, JSContext *sender, JSValueConst data) {
    size_t length;
    uint8_t *bytes = encode(sender, data, &length, MESSAGE_LIMIT);
    if (!bytes)
        return JS_EXCEPTION;
    JSValue copy = JS_ReadObject(ctx, bytes, length, JS_READ_OBJ_REFERENCE);
    js_free(sender, bytes);
    return copy;
}

void worker_discard(JSContext *ctx, WorkerMessages *messages) {
    while (messages->count)
        js_free(ctx, messages->queued[--messages->count].bytes);
    messages->total = 0;
}

static int append(JSContext *ctx, JSValueConst frame, uint32_t index, JSValue value) {
    if (JS_IsException(value))
        return 0;
    return JS_DefinePropertyValueUint32(ctx, frame, index, value, JS_PROP_C_W_E) >= 0;
}

JSValue worker_frame(JSContext *ctx, const WorkerMessages *messages, uint32_t id, int delay,
                     int done) {
    JSValue frame = JS_NewArray(ctx);
    if (JS_IsException(frame))
        return frame;
    if (!append(ctx, frame, 0, JS_NewUint32(ctx, id)) ||
        !append(ctx, frame, 1, JS_NewInt32(ctx, delay)) ||
        !append(ctx, frame, 2, JS_NewBool(ctx, done != 0)))
        goto failed;
    for (uint32_t i = 0; i < messages->count; ++i) {
        const WorkerMessage *item = &messages->queued[i];
        JSValue value = JS_ReadObject(ctx, item->bytes, item->size, JS_READ_OBJ_REFERENCE);
        if (!append(ctx, frame, i + 3, value))
            goto failed;
    }
    return frame;
failed:
    JS_FreeValue(ctx, frame);
    return JS_EXCEPTION;
}
