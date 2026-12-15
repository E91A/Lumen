#include <string.h>
#include "modules.h"

#define MAX_MODULES 16u
#define MAX_SOURCE (512u * 1024u)

typedef struct {
    JSContext *owner;
    JSValue names;
    uint32_t count;
} Dependencies;

typedef struct {
    JSValue sources;
    JSValue links;
    uint32_t loaded;
} Graph;

static int reject_attributes(JSContext *ctx, void *state, JSValueConst attributes) {
    (void)state;
    if (JS_IsUndefined(attributes))
        return 0;
    JS_ThrowTypeError(ctx, "Import attributes are unavailable");
    return -1;
}

static int inert(JSContext *ctx, JSModuleDef *module) {
    (void)module;
    JS_ThrowTypeError(ctx, "Dependency discovery cannot execute a module");
    return -1;
}

static char *specifier(JSContext *ctx, const char *base, const char *name, void *state) {
    (void)base;
    (void)state;
    if (!name[0] || strlen(name) > MAX_MODULE_NAME) {
        JS_ThrowRangeError(ctx, "Invalid module specifier");
        return NULL;
    }
    return js_strdup(ctx, name);
}

static JSModuleDef *discover(JSContext *ctx, const char *name, void *state, JSValueConst attrs) {
    (void)attrs;
    Dependencies *deps = (Dependencies *)state;
    if (deps->count >= MAX_MODULES) {
        JS_ThrowRangeError(ctx, "Too many dependencies");
        return NULL;
    }
    JSValue value = JS_NewString(deps->owner, name);
    if (JS_IsException(value) ||
        JS_DefinePropertyValueUint32(deps->owner, deps->names, deps->count++, value,
                                     JS_PROP_C_W_E) < 0)
        return NULL;

    return JS_NewCModule(ctx, name, inert);
}

JSValue page_dependencies(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self;
    if (argc != 1 || !JS_IsString(argv[0]))
        return JS_ThrowTypeError(ctx, "Expected source");
    size_t length;
    const char *text = JS_ToCStringLen(ctx, &length, argv[0]);
    if (!text)
        return JS_EXCEPTION;
    JSRuntime *rt = JS_GetRuntime(ctx);
    JSContext *probe = length <= MAX_SOURCE ? JS_NewContext(rt) : NULL;
    if (!probe) {
        JS_FreeCString(ctx, text);
        return JS_ThrowRangeError(ctx, "Module exceeds its budget");
    }
    Dependencies deps = {ctx, JS_NewArray(ctx), 0};
    int failed = JS_IsException(deps.names);
    if (!failed) {
        JS_SetModuleLoaderFunc2(rt, specifier, discover, reject_attributes, &deps);
        JSValue result = JS_Eval(probe, text, length, "lumen:probe",
                                 JS_EVAL_TYPE_MODULE | JS_EVAL_FLAG_COMPILE_ONLY);
        JS_SetModuleLoaderFunc(rt, NULL, NULL, NULL);
        failed = JS_IsException(result);
        JS_FreeValue(probe, result);
    }
    JS_FreeCString(ctx, text);
    if (failed)
        JS_FreeValue(probe, JS_GetException(probe));
    JS_FreeContext(probe);
    if (!failed)
        return deps.names;
    JS_FreeValue(ctx, deps.names);
    return JS_ThrowSyntaxError(ctx, "Module could not be parsed");
}

static char *resolve(JSContext *ctx, const char *base, const char *name, void *state) {
    Graph *graph = (Graph *)state;
    JSValue map = JS_GetPropertyStr(ctx, graph->links, base);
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

static JSValue compile(JSContext *ctx, JSValueConst source, const char *name, const char *url) {
    if (!JS_IsString(source))
        return JS_ThrowTypeError(ctx, "Missing module source");
    size_t length;
    const char *text = JS_ToCStringLen(ctx, &length, source);
    if (!text)
        return JS_EXCEPTION;
    JSValue result = length <= MAX_SOURCE ? JS_Eval(ctx, text, length, name,
                                                    JS_EVAL_TYPE_MODULE | JS_EVAL_FLAG_COMPILE_ONLY)
                                          : JS_ThrowRangeError(ctx, "Module exceeds its budget");
    JS_FreeCString(ctx, text);
    if (JS_IsException(result))
        return result;
    JSValue meta = JS_GetImportMeta(ctx, JS_VALUE_GET_PTR(result));
    if (JS_IsException(meta) ||
        JS_DefinePropertyValueStr(ctx, meta, "url", JS_NewString(ctx, url), JS_PROP_C_W_E) < 0) {
        JS_FreeValue(ctx, meta);
        JS_FreeValue(ctx, result);
        return JS_EXCEPTION;
    }
    JS_FreeValue(ctx, meta);
    return result;
}

static JSModuleDef *load(JSContext *ctx, const char *name, void *state, JSValueConst attrs) {
    (void)attrs;
    Graph *graph = (Graph *)state;
    if (++graph->loaded > MAX_MODULES) {
        JS_ThrowRangeError(ctx, "Too many modules");
        return NULL;
    }
    JSValue source = JS_GetPropertyStr(ctx, graph->sources, name);
    if (JS_IsException(source))
        return NULL;
    JSValue compiled = compile(ctx, source, name, name);
    JS_FreeValue(ctx, source);
    if (JS_IsException(compiled))
        return NULL;

    JSModuleDef *module = JS_VALUE_GET_PTR(compiled);
    JS_FreeValue(ctx, compiled);
    return module;
}

JSValue page_module(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self;
    if (argc != 4 || !JS_IsString(argv[0]) || !JS_IsString(argv[1]) || !JS_IsObject(argv[2]) ||
        !JS_IsObject(argv[3]))
        return JS_ThrowTypeError(ctx, "Bad module graph");
    size_t length, url_length;
    const char *name = JS_ToCStringLen(ctx, &length, argv[0]);
    if (!name)
        return JS_EXCEPTION;
    const char *url = JS_ToCStringLen(ctx, &url_length, argv[1]);
    if (!url || !length || length > MAX_MODULE_NAME || url_length > MAX_MODULE_NAME ||
        strlen(name) != length || strlen(url) != url_length) {
        JS_FreeCString(ctx, name);
        if (url)
            JS_FreeCString(ctx, url);
        return JS_ThrowTypeError(ctx, "Bad module name");
    }
    JSRuntime *rt = JS_GetRuntime(ctx);
    Graph graph = {argv[2], argv[3], 0};
    JSValue source = JS_GetPropertyStr(ctx, graph.sources, name);
    JSValue compiled = JS_EXCEPTION;
    if (!JS_IsException(source)) {
        JS_SetModuleLoaderFunc2(rt, resolve, load, reject_attributes, &graph);
        compiled = compile(ctx, source, name, url);
        JS_SetModuleLoaderFunc(rt, NULL, NULL, NULL);
        JS_FreeValue(ctx, source);
    }
    JS_FreeCString(ctx, url);
    JS_FreeCString(ctx, name);

    return JS_IsException(compiled) ? compiled : JS_EvalFunction(ctx, compiled);
}
