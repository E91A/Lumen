#include "characters.h"
#include <stdint.h>
#include <string.h>
#include "reference_data.h"

static JSValue lookup(JSContext *ctx, const char *name, size_t length) {
    size_t left = 0;
    size_t right = sizeof(reference_offsets) / sizeof(reference_offsets[0]) - 1;
    while (left < right) {
        size_t mid = (left + right) / 2;
        size_t offset = reference_offsets[mid];
        const uint8_t *entry = reference_data + offset;
        size_t size = entry[0];
        int order = memcmp(name, entry + 1, size < length ? size : length);
        if (!order && length == size) {
            const char *value = (const char *)(entry + 1 + size);
            size_t bytes = reference_offsets[mid + 1] - offset - 1 - size;
            return JS_NewStringLen(ctx, value, bytes);
        }
        if (order < 0 || (!order && length < size))
            right = mid;
        else
            left = mid + 1;
    }
    return JS_UNDEFINED;
}

JSValue page_character(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self;
    if (argc != 1 || !JS_IsString(argv[0]))
        return JS_UNDEFINED;
    size_t length;
    const char *key = JS_ToCStringLen(ctx, &length, argv[0]);
    if (!key)
        return JS_EXCEPTION;
    JSValue answer = length >= 2 && length <= 32 ? lookup(ctx, key, length) : JS_UNDEFINED;
    JS_FreeCString(ctx, key);
    return answer;
}
