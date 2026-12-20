#include "characters.h"
#include <stdint.h>
#include <string.h>
#include "reference_data.h"

extern int web_valid_utf8(const uint8_t *data, size_t length);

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

JSValue page_encode_utf8(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self;
    if (argc != 1 || !JS_IsString(argv[0]))
        return JS_UNDEFINED;
    size_t length;
    const char *text = JS_ToCStringLen(ctx, &length, argv[0]);
    if (!text)
        return JS_EXCEPTION;
    JSValue bytes = JS_NewUint8ArrayCopy(ctx, (const uint8_t *)text, length);
    JS_FreeCString(ctx, text);
    return bytes;
}

JSValue page_decode_utf8(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self;
    if (argc != 1 || JS_GetTypedArrayType(argv[0]) != JS_TYPED_ARRAY_UINT8)
        return JS_UNDEFINED;
    size_t length;
    const uint8_t *bytes = JS_GetUint8Array(ctx, &length, argv[0]);
    if (!bytes)
        return JS_EXCEPTION;
    if (length > 1024u * 1024u || !web_valid_utf8(bytes, length))
        return JS_UNDEFINED;
    return JS_NewStringLen(ctx, (const char *)bytes, length);
}
