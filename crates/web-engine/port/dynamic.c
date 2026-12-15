#include <string.h>
#include "modules.h"

#define MAX_DYNAMIC_IMPORTS 48u

static JSValue begin_import(JSContext *ctx, PageImports *page, const char *base, const char *name,
                            JSValueConst attributes) {
    if (page->owner != ctx || !base || !base[0] || !name || !name[0] ||
        strlen(base) > MAX_MODULE_NAME || strlen(name) > MAX_MODULE_NAME)
        return JS_ThrowTypeError(ctx, "Invalid module specifier");
    if (!JS_IsUndefined(attributes))
        return JS_ThrowTypeError(ctx, "Import attributes are unavailable");
    if (page->count >= MAX_DYNAMIC_IMPORTS)
        return JS_ThrowRangeError(ctx, "Dynamic import budget reached");
    ++page->count;
    JSValue args[2];
    args[0] = JS_NewString(ctx, base);
    if (JS_IsException(args[0]))
        return JS_EXCEPTION;
    args[1] = JS_NewString(ctx, name);
    JSValue result = JS_IsException(args[1]) ? JS_EXCEPTION
                                             : JS_Call(ctx, page->callback, JS_UNDEFINED, 2, args);
    JS_FreeValue(ctx, args[0]);
    JS_FreeValue(ctx, args[1]);
    if (JS_IsException(result) || JS_IsPromise(result))
        return result;
    JS_FreeValue(ctx, result);
    return JS_ThrowTypeError(ctx, "Invalid module response");
}

void page_import(JSContext *ctx, const char *base, const char *name, JSValue token,
                 JSValueConst attributes, void *opaque) {
    JSValue result = begin_import(ctx, opaque, base, name, attributes);
    JSValue error = JS_IsException(result) ? JS_GetException(ctx) : JS_UNDEFINED;
    if (JS_FinishDynamicImport(ctx, token, result, error) < 0 && JS_HasException(ctx))
        JS_FreeValue(ctx, JS_GetException(ctx));
}

JSValue page_namespace(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self;
    if (argc != 1 || !JS_IsString(argv[0]))
        return JS_ThrowTypeError(ctx, "Expected a module URL");
    size_t length;
    const char *name = JS_ToCStringLen(ctx, &length, argv[0]);
    if (!name)
        return JS_EXCEPTION;
    JSValue result;
    if (length > MAX_MODULE_NAME || strlen(name) != length ||
        ((length < 8 || memcmp(name, "https://", 8)) && (length < 5 || memcmp(name, "data:", 5))))
        result = JS_ThrowTypeError(ctx, "Invalid module URL");
    else
        result = JS_LoadModule(ctx, "lumen:dynamic", name, JS_UNDEFINED);
    JS_FreeCString(ctx, name);
    return result;
}
