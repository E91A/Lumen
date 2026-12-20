#include "channel.h"
#include <stdlib.h>
#include <string.h>
#include "quickjs.h"
#include "modules.h"
#include "characters.h"
#include "workers.h"

typedef struct {
    const char *name;
    const unsigned char *data;
    size_t size;
} PageFeature;

#include "bootstrap.h"

#define MAX_INPUT (3584u * 1024u + 640u)
#define MAX_IMAGE_FILE (384u * 1024u)
#define MAX_SCRIPT (5u * 1024u * 1024u)
#define MAX_TREE (1024u * 1024u)
#define PHASE_MS 3500u
#define EVENT_LIMIT_MS 6500u
#define PHASE_POLLS 640u
#define JOB_BATCH 256u
#define MAX_JOBS (4u * JOB_BATCH)

static uint8_t input[512];

static struct {
    uint64_t soft;
    uint64_t hard;
    uint32_t polls_left;
} budget;

static int expired;
static uint32_t stage;
static size_t pressure_limit;

static struct {
    JSValue script;
    const uint8_t *body;
    size_t length;
    size_t size;
} archive;

typedef int (*ScriptReader)(const uint8_t *, size_t, size_t, uint8_t *, size_t);
extern int web_script_slice(const uint8_t *, size_t, size_t, uint8_t *, size_t);
extern JSValue eval_packed(JSContext *, const char *, size_t, const uint8_t *, size_t, ScriptReader,
                           const char *, int);

extern void web_block_compilation(JSContext *);
extern size_t web_script_usage(const JSRuntime *);

static JSValue page_feature(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self;
    if (argc != 1 || !JS_IsString(argv[0]))
        return JS_ThrowTypeError(ctx, "Expected feature name");
    size_t length;
    const char *name = JS_ToCStringLen(ctx, &length, argv[0]);
    if (!name)
        return JS_EXCEPTION;
    for (size_t i = 0; i < sizeof(features) / sizeof(*features); ++i) {
        const PageFeature *feature = &features[i];
        if (length != strlen(feature->name) || memcmp(name, feature->name, length))
            continue;
        JS_FreeCString(ctx, name);
        JSValue unit = JS_ReadObject(ctx, feature->data, feature->size, JS_READ_OBJ_BYTECODE);
        if (JS_IsException(unit))
            return unit;
        return JS_EvalFunction(ctx, unit);
    }
    JS_FreeCString(ctx, name);
    return JS_ThrowTypeError(ctx, "Unknown feature");
}

static JSValue page_block_compilation(JSContext *ctx, JSValueConst self, int argc,
                                      JSValueConst *argv) {
    (void)self;
    (void)argc;
    (void)argv;
    web_block_compilation(ctx);
    return JS_UNDEFINED;
}

static JSValue page_stage(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self;
    uint32_t value = 0;
    if (argc == 1 && !JS_ToUint32(ctx, &value, argv[0]) && value <= 31)
        stage = value;
    return JS_UNDEFINED;
}

static JSValue page_collect(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self;
    (void)argc;
    (void)argv;
    static size_t retained;
    JSRuntime *runtime = JS_GetRuntime(ctx);
    const size_t usage = web_script_usage(runtime);
    if (usage < retained) {
        retained = usage;
    } else if (usage - retained >= 512u * 1024u) {
        JS_RunGC(runtime);
        retained = web_script_usage(runtime);
    }
    return JS_NewBool(ctx, retained >= pressure_limit);
}

extern size_t web_css(const char *text, size_t length, const char *names, size_t name_length,
                      char *out);
extern size_t web_packed_css(const uint8_t *data, size_t length, const char *names,
                             size_t name_length, char *out, size_t capacity, uint8_t *limited);
extern int web_integrity(const uint8_t *, size_t, const char *, size_t, int);
extern int web_module_digests(const uint8_t *, size_t, uint8_t *, size_t);
extern size_t web_packed_script(const uint8_t *input, size_t length, uint8_t *out, size_t capacity);
extern uint32_t web_bounds(const void *state, uint32_t element, int32_t *rect, uint32_t capacity);
extern int web_render(void *state, const char *text, size_t length, int batch);
extern uint32_t web_image_room(void *images, uint32_t batch);
extern uint32_t web_canvas(void *state, uint32_t slot, uint32_t width, uint32_t height,
                           const uint8_t *pixels, size_t length);
extern uint32_t web_decode(void *images, const char *encoded, size_t length, int encoding,
                           uint32_t count, uint32_t edge);

static void begin_phase(uint64_t now) {
    budget.soft = now + PHASE_MS;
    budget.polls_left = PHASE_POLLS;
}

static void begin_event(void) {
    const uint64_t now = web_milliseconds();
    budget.hard = now + EVENT_LIMIT_MS;
    begin_phase(now);
}

static int check_time(JSContext *ctx, void *unused) {
    (void)ctx;
    (void)unused;
    const uint64_t now = web_milliseconds();
    if (budget.polls_left)
        --budget.polls_left;
    if (now > budget.hard || (!budget.polls_left && now > budget.soft))
        expired = 1;
    return expired != 0;
}

static JSValue page_bounds(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self;
    uint32_t id;
    int32_t rect[10];
    if (argc != 1)
        return JS_NULL;
    if (JS_ToUint32(ctx, &id, argv[0]))
        return JS_EXCEPTION;
    const uint32_t length =
        web_bounds(JS_GetContextOpaque(ctx), id, rect, sizeof(rect) / sizeof(*rect));
    if (!length)
        return JS_NULL;
    JSValue result = JS_NewArray(ctx);
    if (JS_IsException(result))
        return result;
    for (uint32_t i = 0; i < length; ++i) {
        if (JS_DefinePropertyValueUint32(ctx, result, i, JS_NewInt32(ctx, rect[i]), JS_PROP_C_W_E) <
            0) {
            JS_FreeValue(ctx, result);
            return JS_EXCEPTION;
        }
    }
    return result;
}

static JSValue page_draw(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self;
    if ((argc != 1 && argc != 2) || !JS_IsString(argv[0]))
        return JS_FALSE;
    size_t length;
    const char *text = JS_ToCStringLen(ctx, &length, argv[0]);
    if (!text)
        return JS_EXCEPTION;
    int result = length <= MAX_TREE ? web_render(JS_GetContextOpaque(ctx), text, length,
                                                 argc == 2 && JS_ToBool(ctx, argv[1]))
                                    : 0;
    JS_FreeCString(ctx, text);
    return result < 0 ? JS_NULL : JS_NewBool(ctx, result != 0);
}

static JSValue page_canvas(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self;
    uint32_t slot, width, height;
    if (argc != 4 || !JS_IsArrayBuffer(argv[3]) || JS_ToUint32(ctx, &slot, argv[0]) ||
        JS_ToUint32(ctx, &width, argv[1]) || JS_ToUint32(ctx, &height, argv[2]))
        return JS_ThrowTypeError(ctx, "Invalid canvas frame");
    size_t length;
    const uint8_t *pixels = JS_GetArrayBuffer(ctx, &length, argv[3]);
    if (!pixels)
        return JS_EXCEPTION;
    return JS_NewUint32(ctx,
                        web_canvas(JS_GetContextOpaque(ctx), slot, width, height, pixels, length));
}

static JSValue page_filter_css(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self;
    if (argc != 2 || !JS_IsString(argv[0]) || !JS_IsString(argv[1]))
        return JS_UNDEFINED;
    size_t length, names_length;
    const char *text = JS_ToCStringLen(ctx, &length, argv[0]);
    if (!text)
        return JS_EXCEPTION;
    const char *names = JS_ToCStringLen(ctx, &names_length, argv[1]);
    if (!names) {
        JS_FreeCString(ctx, text);
        return JS_EXCEPTION;
    }
    JSValue result = JS_UNDEFINED;
    char *out = length && length <= 160 * 1024 ? malloc(length) : NULL;
    if (out) {
        size_t used = web_css(text, length, names, names_length, out);
        if (used <= length)
            result = JS_NewStringLen(ctx, out, used);
        free(out);
    }
    JS_FreeCString(ctx, names);
    JS_FreeCString(ctx, text);
    return result;
}

enum integrity_format { INTEGRITY_RAW, INTEGRITY_STYLESHEET, INTEGRITY_MODULE };

static JSValue check_integrity(JSContext *ctx, JSValueConst *argv, enum integrity_format format) {
    size_t meta_len = 0, len = 0;
    const char *meta = JS_ToCStringLen(ctx, &meta_len, argv[1]);
    if (!meta)
        return JS_EXCEPTION;
    int array = JS_IsArrayBuffer(argv[0]);
    const uint8_t *payload = array ? JS_GetArrayBuffer(ctx, &len, argv[0])
                                   : (const uint8_t *)JS_ToCStringLen(ctx, &len, argv[0]);
    if (!payload) {
        JS_FreeCString(ctx, meta);
        return JS_EXCEPTION;
    }
    int matched = web_integrity(payload, len, meta, meta_len, format);
    if (!array)
        JS_FreeCString(ctx, (const char *)payload);
    JS_FreeCString(ctx, meta);
    return JS_NewBool(ctx, matched);
}

static JSValue page_integrity(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self;
    if ((argc != 2 && argc != 3) || !JS_IsString(argv[1]) ||
        !(JS_IsString(argv[0]) || JS_IsArrayBuffer(argv[0])) || (argc == 3 && !JS_IsBool(argv[2])))
        return JS_FALSE;
    int packed = JS_IsArrayBuffer(argv[0]) && !(argc == 3 && JS_ToBool(ctx, argv[2]));
    return check_integrity(ctx, argv, packed ? INTEGRITY_STYLESHEET : INTEGRITY_RAW);
}

static JSValue page_verify_module(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self;
    if (argc != 2 || !JS_IsArrayBuffer(argv[0]) || !JS_IsString(argv[1]))
        return JS_FALSE;
    return check_integrity(ctx, argv, INTEGRITY_MODULE);
}

static JSValue page_unpack_css(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self;
    if (argc != 3 || !JS_IsArrayBuffer(argv[0]) || !JS_IsString(argv[1]) || !JS_IsBool(argv[2]))
        return JS_UNDEFINED;
    size_t length = 0, names_length;
    const char *names = JS_ToCStringLen(ctx, &names_length, argv[1]);
    if (!names)
        return JS_EXCEPTION;
    const uint8_t *data = JS_GetArrayBuffer(ctx, &length, argv[0]);
    if (!data) {
        JS_FreeCString(ctx, names);
        return JS_EXCEPTION;
    }
    const size_t capacity = (JS_ToBool(ctx, argv[2]) ? 320 : 160) * 1024;
    char *out = malloc(capacity);
    JSValue result = JS_UNDEFINED;
    if (out) {
        uint8_t limited = 0;
        size_t used = web_packed_css(data, length, names, names_length, out, capacity, &limited);
        if (used <= capacity) {
            result = JS_NewStringLen(ctx, out, used);
            if (limited && !JS_IsException(result)) {
                JSValue wrapped = JS_NewObjectProto(ctx, JS_NULL);
                if (JS_IsException(wrapped)) {
                    JS_FreeValue(ctx, result);
                    result = JS_EXCEPTION;
                } else if (JS_DefinePropertyValueStr(ctx, wrapped, "text", result, 0) < 0) {
                    JS_FreeValue(ctx, wrapped);
                    result = JS_EXCEPTION;
                } else
                    result = wrapped;
            }
        }
        free(out);
    }
    JS_FreeCString(ctx, names);
    return result;
}

static JSValue page_image_room(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self;
    uint32_t batch = 0;
    if (argc != 1)
        return JS_NewUint32(ctx, 0);
    if (JS_ToUint32(ctx, &batch, argv[0]))
        return JS_EXCEPTION;
    return JS_NewUint32(ctx, web_image_room(JS_GetContextOpaque(ctx), batch));
}

static JSValue page_image(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self;
    uint32_t count = 0, edge = 0;
    if (argc != 4 || !(JS_IsString(argv[0]) || JS_IsArrayBuffer(argv[0])))
        return JS_NewUint32(ctx, 0);
    if (JS_ToUint32(ctx, &count, argv[2]) || JS_ToUint32(ctx, &edge, argv[3]))
        return JS_EXCEPTION;
    size_t length;
    if (JS_IsArrayBuffer(argv[0])) {
        const uint8_t *data = JS_GetArrayBuffer(ctx, &length, argv[0]);
        if (!data)
            return JS_EXCEPTION;
        return JS_NewUint32(
            ctx, web_decode(JS_GetContextOpaque(ctx), (const char *)data, length, 2, count, edge));
    }
    const char *text = JS_ToCStringLen(ctx, &length, argv[0]);
    if (!text)
        return JS_EXCEPTION;
    uint32_t id =
        web_decode(JS_GetContextOpaque(ctx), text, length, JS_ToBool(ctx, argv[1]), count, 0);
    JS_FreeCString(ctx, text);
    return JS_NewUint32(ctx, id);
}

static JSValue page_request(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self;
    uint32_t ticket;
    if (argc != 2 || !JS_IsString(argv[0]) || JS_ToUint32(ctx, &ticket, argv[1]))
        return JS_FALSE;
    size_t length;
    const char *text = JS_ToCStringLen(ctx, &length, argv[0]);
    if (!text)
        return JS_EXCEPTION;
    size_t max_length = length >= 4 && !memcmp(text, "CSS ", 4) ? 1540 : 512;
    int accepted = length <= max_length && web_resource(text, length, ticket);
    JS_FreeCString(ctx, text);
    return JS_NewBool(ctx, accepted);
}

static int archived(JSValueConst source) {
    return archive.body && JS_VALUE_GET_PTR(archive.script) == JS_VALUE_GET_PTR(source);
}

static JSValue page_module_digests(JSContext *ctx, JSValueConst self, int argc,
                                   JSValueConst *argv) {
    (void)self;
    if (argc != 1 || !JS_IsString(argv[0]))
        return JS_UNDEFINED;
    size_t size;
    const char *text = JS_ToCStringLen(ctx, &size, argv[0]);
    if (!text)
        return JS_EXCEPTION;
    uint8_t record[32 + 48 + 64];
    int success = web_module_digests((const uint8_t *)text, size, record, sizeof(record));
    JS_FreeCString(ctx, text);
    if (!success)
        return JS_UNDEFINED;
    JSValue copy = JS_NewArrayBufferCopy(ctx, record, sizeof(record));
    if (!JS_IsException(copy))
        return copy;
    JS_FreeValue(ctx, JS_GetException(ctx));
    return JS_UNDEFINED;
}

JSValue page_eval(JSContext *ctx, JSValueConst source, const char *name, size_t limit, int flags) {
    size_t length;
    const char *text = JS_ToCStringLen(ctx, &length, source);
    if (!text)
        return JS_EXCEPTION;
    JSValue result;
    if (length > limit)
        result = JS_ThrowRangeError(ctx, "Script exceeds the page limit");
    else if (archived(source) && archive.size == length)
        result = eval_packed(ctx, text, length, archive.body, archive.length, web_script_slice,
                             name, flags);
    else
        result = JS_Eval(ctx, text, length, name, flags);
    JS_FreeCString(ctx, text);
    return result;
}

static JSValue page_execute(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self;
    if (argc != 2 || !JS_IsString(argv[0]) || !JS_IsString(argv[1]))
        return JS_UNDEFINED;
    size_t size;
    const char *name = JS_ToCStringLen(ctx, &size, argv[1]);
    if (!name)
        return JS_EXCEPTION;
    JSValue result = !size || size > 32 || strlen(name) != size
                         ? JS_ThrowTypeError(ctx, "Invalid script name")
                         : page_eval(ctx, argv[0], name, MAX_SCRIPT, JS_EVAL_TYPE_GLOBAL);
    JS_FreeCString(ctx, name);
    return result;
}

static JSValue page_timer(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self;
    uint32_t delay;
    if (argc != 1 || JS_ToUint32(ctx, &delay, argv[0]))
        return JS_EXCEPTION;
    web_schedule(delay);
    return JS_UNDEFINED;
}

static JSValue page_now(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self;
    (void)argv;
    (void)argc;
    return JS_NewFloat64(ctx, (double)web_milliseconds());
}

static void bind(JSContext *ctx, JSValue object, const char *name, JSCFunction *fn, int arity) {
    JSValue function = JS_NewCFunction(ctx, fn, name, arity);
    if (JS_IsException(function) || JS_SetPropertyStr(ctx, object, name, function) < 0)
        web_stop(1);
}

static JSValue read_script(JSContext *ctx, const uint8_t *body, size_t length) {
    if (length < 18)
        return JS_UNDEFINED;
    const uint8_t *tail = body + length - 4;
    uint32_t size = (uint32_t)tail[0] | ((uint32_t)tail[1] << 8) | ((uint32_t)tail[2] << 16) |
                    ((uint32_t)tail[3] << 24);
    if (!size || size > MAX_SCRIPT)
        return JS_UNDEFINED;
    uint8_t *source = malloc(size + 1);
    if (!source)
        return JS_UNDEFINED;
    size_t written = web_packed_script(body, length, source, size + 1);
    JSValue result =
        written == size ? JS_NewStringLen(ctx, (const char *)source, size) : JS_UNDEFINED;
    free(source);
    if (JS_IsString(result) && length < size) {
        archive.script = JS_DupValue(ctx, result);
        archive.body = body;
        archive.length = length;
        archive.size = size;
    }
    if (JS_IsException(result)) {
        JS_FreeValue(ctx, JS_GetException(ctx));
        return JS_UNDEFINED;
    }
    return result;
}

static JSValue read_message(JSContext *ctx, uint8_t *message, size_t used, JSValue *payload) {
    int sheet = used >= 8 && !memcmp(message, "SHEET\t", 6);
    int packed = used >= 9 && !memcmp(message, "SCRIPT\t", 7);
    int resource = used >= 12 && !memcmp(message, "RESOURCE\t", 9);
    if (used > 128u * 1024u || (packed && used > 32u * 1024u))
        JS_RunGC(JS_GetRuntime(ctx));
    if (used > 5 && !memcmp(message, "LOAD\t", 5)) {
        size_t end = 5;
        while (end < used && end < 640 && message[end] != '\n')
            ++end;
        if (end == used || end >= 640)
            return JS_ThrowTypeError(ctx, "Invalid page header");
        *payload = JS_NewStringLen(ctx, (const char *)message + end + 1, used - end - 1);
        return JS_NewStringLen(ctx, (const char *)message, end);
    }
    if (used > 8 && !memcmp(message, "BINARY\t", 7)) {
        size_t end = 7;
        while (end < used && end < 64 && message[end] != '\n')
            ++end;
        if (end >= used || end == 64 || used - end - 1 > MAX_IMAGE_FILE)
            return JS_ThrowTypeError(ctx, "Invalid image header");
        *payload = JS_NewArrayBufferCopy(ctx, message + end + 1, used - end - 1);
        if (JS_IsException(*payload)) {
            JS_FreeValue(ctx, JS_GetException(ctx));
            *payload = JS_UNDEFINED;
        }
        return JS_NewStringLen(ctx, (const char *)message, end);
    }
    if (packed) {
        size_t end = 7;
        while (end < used && end < 17 && message[end] >= '0' && message[end] <= '9')
            ++end;
        if (end == 7 || end >= used || message[end] != '\n')
            return JS_ThrowTypeError(ctx, "Invalid script header");
        *payload = read_script(ctx, message + end + 1, used - end - 1);
        return JS_NewStringLen(ctx, (const char *)message, end);
    }
    JSValue text = sheet ? JS_NewArrayBufferCopy(ctx, message, used)
                         : JS_NewStringLen(ctx, (const char *)message, used);
    if ((sheet || resource) && JS_IsException(text)) {
        JS_FreeValue(ctx, JS_GetException(ctx));
        JS_RunGC(JS_GetRuntime(ctx));
        size_t end = sheet ? 6 : 9;
        while (end < used && end < 19 && message[end] >= '0' && message[end] <= '9')
            ++end;
        text = JS_NewStringLen(ctx, (const char *)message, end);
    }
    return text;
}

static void drain_jobs(JSRuntime *runtime) {
    JSContext *job = NULL;
    for (unsigned count = 1; count <= MAX_JOBS; ++count) {
        int ran = JS_ExecutePendingJob(runtime, &job);
        if (expired)
            web_stop(64 + stage);
        if (!ran)
            return;
        if (ran < 0 && job)
            JS_FreeValue(job, JS_GetException(job));
        if (count % JOB_BATCH == 0) {
            if (!JS_IsJobPending(runtime))
                return;
            const uint64_t now = web_milliseconds();
            if (count == MAX_JOBS || now >= budget.soft || now >= budget.hard)
                web_stop(95);
        }
    }
}

static void dispatch(JSContext *ctx, JSValue handler, JSValue value, JSValue payload, int flush) {
    JSValue argv[] = {value, payload};
    JSValue result = JS_Call(ctx, handler, JS_UNDEFINED,
                             flush                     ? 0
                             : JS_IsUndefined(payload) ? 1
                                                       : 2,
                             argv);
    JS_FreeValue(ctx, payload);
    JS_FreeValue(ctx, value);
    if (expired)
        web_stop(64 + stage);
    if (JS_IsException(result))
        web_stop(flush && stage ? stage : flush ? 6 : 5);
    JS_FreeValue(ctx, result);
}

__declspec(noreturn) void browser_main(uintptr_t seed, uint64_t epoch_ms, void *images) {
    __security_cookie = seed;
    clock_start(epoch_ms);
    budget.soft = budget.hard = web_milliseconds() + 6000;
    JSRuntime *runtime = JS_NewRuntime();
    if (!runtime)
        web_stop(1);
    const size_t heap = web_heap_limit();
    const size_t mib = 1024u * 1024u;
    size_t limit = 3200u * 1024u;
    if (heap >= 32u * mib)
        limit = heap - 4u * mib;
    else if (heap > 5u * mib)
        limit = (heap - 1536u * 1024u) * 4u / 5u;
    JS_SetMemoryLimit(runtime, limit);
    pressure_limit = limit - limit / 8u;
    JS_SetMaxStackSize(runtime, 1536u * 1024u);
    JS_SetInterruptHandler(runtime, check_time, NULL);
    JSContext *ctx = JS_NewContext(runtime);
    if (!ctx)
        web_stop(1);
    JS_SetContextOpaque(ctx, images);
    JSValue port = JS_NewObject(ctx);
    JSValue global = JS_GetGlobalObject(ctx);
    bind(ctx, port, "feature", page_feature, 1);
    bind(ctx, port, "blockCompilation", page_block_compilation, 0);
    bind(ctx, port, "character", page_character, 1);
    bind(ctx, port, "encodeUTF8", page_encode_utf8, 1);
    bind(ctx, port, "decodeUTF8", page_decode_utf8, 1);
    worker_limits(check_time, limit);
    bind(ctx, port, "workerOpen", worker_open, 5);
    bind(ctx, port, "workerStep", worker_step, 1);
    bind(ctx, port, "workerStop", worker_stop, 1);
    bind(ctx, port, "stage", page_stage, 1);
    bind(ctx, port, "collect", page_collect, 0);
    bind(ctx, port, "draw", page_draw, 2);
    bind(ctx, port, "bounds", page_bounds, 1);
    bind(ctx, port, "image", page_image, 4);
    bind(ctx, port, "imageRoom", page_image_room, 1);
    bind(ctx, port, "canvas", page_canvas, 4);
    bind(ctx, port, "filterStyles", page_filter_css, 2);
    bind(ctx, port, "integrity", page_integrity, 2);
    bind(ctx, port, "unpackStyles", page_unpack_css, 3);
    bind(ctx, port, "execute", page_execute, 2);
    bind(ctx, port, "prepare", page_prepare, 3);
    bind(ctx, port, "moduleDigests", page_module_digests, 1);
    bind(ctx, port, "verifyModule", page_verify_module, 2);
    bind(ctx, port, "module", page_module, 2);
    bind(ctx, port, "namespace", page_namespace, 1);
    bind(ctx, port, "request", page_request, 2);
    bind(ctx, port, "schedule", page_timer, 1);
    bind(ctx, port, "now", page_now, 0);
    if (JS_SetPropertyStr(ctx, global, "__lumen", port) < 0)
        web_stop(1);
    JS_FreeValue(ctx, global);

    JSValue unit = JS_ReadObject(ctx, bootstrap, sizeof(bootstrap), JS_READ_OBJ_BYTECODE);
    if (JS_IsException(unit))
        web_stop(2);
    JSValue handler = JS_EvalFunction(ctx, unit);
    if (JS_IsException(handler) || !JS_IsFunction(ctx, handler))
        web_stop(2);
    PageImports imports = {ctx, JS_GetPropertyStr(ctx, handler, "importModule"), 0};
    if (JS_IsException(imports.callback) || !JS_IsFunction(ctx, imports.callback))
        web_stop(2);
    JS_SetDynamicImportFunc(runtime, page_import, &imports);
    for (;;) {
        size_t used = web_receive(input, sizeof(input));
        if (!used || used > MAX_INPUT)
            web_stop(4);
        uint8_t *message = input;
        if (used > sizeof(input)) {
            message = malloc(used);
            if (!message)
                web_stop(1);
            if (web_receive(message, used) != used)
                web_stop(4);
        }
        begin_event();
        JSValue payload = JS_UNDEFINED;
        JSValue text = read_message(ctx, message, used, &payload);
        if (!archive.body && message != input)
            free(message);
        if (JS_IsException(text) || JS_IsException(payload))
            web_stop(1);
        dispatch(ctx, handler, text, payload, 0);

        drain_jobs(runtime);

        if (archive.body) {
            JS_FreeValue(ctx, archive.script);
            archive.body = NULL;
            if (message != input)
                free(message);
        }
        begin_phase(web_milliseconds());
        dispatch(ctx, handler, JS_UNDEFINED, JS_UNDEFINED, 1);
    }
}
