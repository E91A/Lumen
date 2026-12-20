#include <string.h>
#include "modules.h"

#define MAX_MODULES 96u
#define MAX_SOURCE (512u * 1024u)

extern JSValue web_prepared_module(JSContext *, JSValueConst);
extern JSValue web_import_names(JSContext *, JSValueConst, int);

static int link_failed;

static int reject_attributes(JSContext *ctx, void *state, JSValueConst attributes) {
    (void)state;
    if (JS_IsUndefined(attributes))
        return 0;
    JS_ThrowTypeError(ctx, "Import attributes are unavailable");
    return -1;
}

static char *resolve(JSContext *ctx, const char *base, const char *name, void *state) {
    JSValueConst *links = state;
    JSValue map = JS_GetPropertyStr(ctx, *links, base);
    if (JS_IsException(map))
        return NULL;
    JSValue target = JS_IsObject(map) ? JS_GetPropertyStr(ctx, map, name) : JS_UNDEFINED;
    JS_FreeValue(ctx, map);
    if (JS_IsException(target))
        return NULL;
    char *result = NULL;
    if (JS_IsString(target)) {
        size_t length;
        const char *url = JS_ToCStringLen(ctx, &length, target);
        if (url) {
            if (length && length <= MAX_MODULE_NAME && strlen(url) == length)
                result = js_strndup(ctx, url, length);
            JS_FreeCString(ctx, url);
        }
    }
    JS_FreeValue(ctx, target);
    if (!result && !JS_HasException(ctx))
        JS_ThrowTypeError(ctx, "Unresolved import");
    return result;
}

static JSValue prepare(JSContext *ctx, JSValueConst text, JSValueConst name, JSValueConst url) {
    JSValue unit = web_prepared_module(ctx, name);
    if (!JS_IsUndefined(unit))
        return unit;

    size_t length;
    const char *file = JS_ToCStringLen(ctx, &length, name);
    if (!file)
        return JS_EXCEPTION;
    if (!length || length > MAX_MODULE_NAME || strlen(file) != length) {
        JS_FreeCString(ctx, file);
        return JS_ThrowTypeError(ctx, "Bad module name");
    }

    int flags = JS_EVAL_TYPE_MODULE | JS_EVAL_FLAG_COMPILE_ONLY | JS_EVAL_FLAG_DEFER_LINK;
    unit = page_eval(ctx, text, file, MAX_SOURCE, flags);
    JS_FreeCString(ctx, file);
    if (JS_IsException(unit))
        return unit;
    JSValue meta = JS_GetImportMeta(ctx, JS_VALUE_GET_PTR(unit));
    if (JS_IsException(meta) ||
        JS_DefinePropertyValueStr(ctx, meta, "url", JS_DupValue(ctx, url), JS_PROP_C_W_E) < 0) {
        JS_FreeValue(ctx, unit);
        unit = JS_EXCEPTION;
    }
    JS_FreeValue(ctx, meta);
    return unit;
}

JSValue page_prepare(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self;
    if (link_failed || argc != 3 || !JS_IsString(argv[0]) || !JS_IsString(argv[1]) ||
        !JS_IsString(argv[2]))
        return JS_ThrowTypeError(ctx, "Bad module source");

    JSValue unit = prepare(ctx, argv[0], argv[1], argv[2]);
    if (JS_IsException(unit))
        return unit;
    JSValue names = web_import_names(ctx, unit, MAX_MODULES);
    JS_FreeValue(ctx, unit);
    return names;
}

JSValue page_module(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self;
    if (link_failed || argc != 2 || !JS_IsString(argv[0]) || !JS_IsObject(argv[1]))
        return JS_ThrowTypeError(ctx, "Bad module graph");
    JSValue unit = web_prepared_module(ctx, argv[0]);
    if (JS_IsException(unit))
        return unit;
    if (JS_IsUndefined(unit))
        return JS_ThrowTypeError(ctx, "Missing prepared module");

    JSRuntime *rt = JS_GetRuntime(ctx);
    JSValueConst links = argv[1];
    JS_SetModuleLoaderFunc2(rt, resolve, NULL, reject_attributes, &links);
    int status = JS_ResolveModule(ctx, unit);
    JS_SetModuleLoaderFunc(rt, NULL, NULL, NULL);
    if (status < 0) {
        link_failed = 1;
        JS_FreeValue(ctx, unit);
        return JS_EXCEPTION;
    }
    return JS_EvalFunction(ctx, unit);
}
