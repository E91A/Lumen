#include "channel.h"
#include "workers.h"
#include "worker_messages.h"
#include "worker_scope.h"
#include <string.h>

#define MAX_WORKERS 2u
#define MAX_CREATED 12u
#define SOURCE_LIMIT (512u * 1024u)
#define WORKER_LIMIT (8u * 1024u * 1024u)
#define STACK_LIMIT (512u * 1024u)
#define RESERVE (256u * 1024u)
#define JOB_LIMIT 64u
#define TURN_LIMIT 512u
#define START_MS 2000u
#define TURN_MS 125u

typedef struct {
    JSRuntime *runtime;
    JSContext *ctx;
    JSValue dispatch;
    WorkerMessages replies;
    uint64_t deadline;
    uint32_t id;
    uint32_t turns;
    int busy;
    int closed;
    int expired;
} Worker;

static Worker slots[MAX_WORKERS];
static JSInterruptHandler *page_check;
static size_t page_limit;
static uint32_t created;

extern void web_block_compilation(JSContext *);
extern size_t web_script_usage(const JSRuntime *);

void worker_limits(JSInterruptHandler *check, size_t limit) {
    page_check = check;
    page_limit = limit;
}

static size_t remaining(const Worker *except) {
    size_t available = page_limit;
    for (unsigned i = 0; i < MAX_WORKERS; ++i) {
        const Worker *slot = &slots[i];
        if (slot != except && slot->runtime) {
            const size_t used = web_script_usage(slot->runtime);
            if (used >= available)
                return 0;
            available -= used;
        }
    }
    return available;
}

static int grant(JSContext *parent, Worker *worker) {
    const size_t available = remaining(worker);
    const size_t used = web_script_usage(JS_GetRuntime(parent));
    if (available < used + RESERVE)
        return 0;
    const size_t free_bytes = available - used - RESERVE;
    const size_t limit = free_bytes < WORKER_LIMIT ? free_bytes : WORKER_LIMIT;
    if (limit < RESERVE || web_script_usage(worker->runtime) >= limit)
        return 0;
    JS_SetMemoryLimit(worker->runtime, limit);
    return 1;
}

static int interrupt(JSContext *ctx, void *opaque) {
    Worker *worker = opaque;
    if (web_milliseconds() > worker->deadline || page_check(ctx, NULL))
        worker->expired = 1;
    return worker->expired;
}

static JSValue release(JSContext *parent, Worker *worker) {
    if (worker->ctx) {
        worker_discard(worker->ctx, &worker->replies);
        JS_FreeValue(worker->ctx, worker->dispatch);
        JS_FreeContext(worker->ctx);
    }
    if (worker->runtime)
        JS_FreeRuntime(worker->runtime);
    memset(worker, 0, sizeof(*worker));
    JS_SetMemoryLimit(JS_GetRuntime(parent), remaining(NULL));
    return JS_NULL;
}

static Worker *find(JSContext *parent, JSValueConst handle) {
    uint32_t id;
    if (!JS_IsNumber(handle) || JS_ToUint32(parent, &id, handle) || !id)
        return NULL;
    for (unsigned i = 0; i < MAX_WORKERS; ++i)
        if (slots[i].id == id)
            return &slots[i];
    return NULL;
}

static JSValue worker_send(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self;
    Worker *worker = JS_GetContextOpaque(ctx);
    const int ok = argc == 1 && !worker->closed && worker_queue(ctx, &worker->replies, argv[0]);
    return JS_NewBool(ctx, ok != 0);
}

static JSValue worker_close(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self;
    (void)argc;
    (void)argv;
    Worker *worker = JS_GetContextOpaque(ctx);
    worker->closed = 1;
    return JS_UNDEFINED;
}

static JSValue worker_now(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self;
    (void)argc;
    (void)argv;
    return JS_NewFloat64(ctx, (double)web_milliseconds());
}

static int put(JSContext *ctx, JSValueConst obj, const char *name, JSValue value) {
    return !JS_IsException(value) && JS_DefinePropertyValueStr(ctx, obj, name, value, 0) >= 0;
}

static int copy_string(JSContext *ctx, JSValueConst obj, const char *name, JSContext *parent,
                       JSValueConst value) {
    size_t length;
    const char *text = JS_ToCStringLen(parent, &length, value);
    if (!text) {
        JS_FreeValue(parent, JS_GetException(parent));
        return 0;
    }
    const int ok = length <= 2048 && put(ctx, obj, name, JS_NewStringLen(ctx, text, length));
    JS_FreeCString(parent, text);
    return ok;
}

static int bootstrap(Worker *worker, JSContext *parent, JSValueConst *args) {
    JSContext *ctx = worker->ctx;
    JSValue scope = JS_NewObjectProto(ctx, JS_NULL);
    if (JS_IsException(scope))
        return 0;
    const int ready = put(ctx, scope, "send", JS_NewCFunction(ctx, worker_send, "send", 1)) &&
                      put(ctx, scope, "close", JS_NewCFunction(ctx, worker_close, "close", 0)) &&
                      put(ctx, scope, "now", JS_NewCFunction(ctx, worker_now, "now", 0)) &&
                      copy_string(ctx, scope, "url", parent, args[1]) &&
                      copy_string(ctx, scope, "name", parent, args[2]) &&
                      copy_string(ctx, scope, "language", parent, args[3]) &&
                      copy_string(ctx, scope, "origin", parent, args[4]);
    if (ready) {
        JSValue unit = JS_ReadObject(ctx, worker_scope, sizeof(worker_scope), JS_READ_OBJ_BYTECODE);
        if (!JS_IsException(unit)) {
            JSValue make = JS_EvalFunction(ctx, unit);
            if (!JS_IsException(make)) {
                worker->dispatch = JS_Call(ctx, make, JS_UNDEFINED, 1, &scope);
                JS_FreeValue(ctx, make);
            }
        }
    }
    JS_FreeValue(ctx, scope);
    return JS_IsFunction(ctx, worker->dispatch);
}

static JSValue finish(JSContext *parent, Worker *worker) {
    JSContext *ctx = worker->ctx;
    unsigned jobs = 0;
    while (!worker->closed && JS_IsJobPending(worker->runtime)) {
        JSContext *owner = NULL;
        if (++jobs > JOB_LIMIT || interrupt(ctx, worker) ||
            JS_ExecutePendingJob(worker->runtime, &owner) < 0)
            return release(parent, worker);
    }
    if (interrupt(ctx, worker))
        return release(parent, worker);
    int32_t delay = -1;
    if (!worker->closed) {
        JSValue mode = JS_NewInt32(ctx, 2);
        JSValue next = JS_Call(ctx, worker->dispatch, JS_UNDEFINED, 1, &mode);
        const int valid = JS_IsNumber(next) && !JS_ToInt32(ctx, &delay, next);
        JS_FreeValue(ctx, next);
        if (!valid || delay < -1 || delay > 3600000 || worker->expired)
            return release(parent, worker);
    }
    JS_SetMemoryLimit(JS_GetRuntime(parent), remaining(NULL));
    JSValue frame = worker_frame(parent, &worker->replies, worker->id, delay, worker->closed);
    worker_discard(ctx, &worker->replies);
    if (worker->closed || JS_IsException(frame))
        release(parent, worker);
    else
        worker->busy = 0;
    return frame;
}

JSValue worker_open(JSContext *parent, JSValueConst self, int argc, JSValueConst *args) {
    (void)self;
    if (argc != 5 || created >= MAX_CREATED)
        return JS_NULL;
    for (int i = 0; i < argc; ++i)
        if (!JS_IsString(args[i]))
            return JS_NULL;
    Worker *worker = NULL;
    for (unsigned i = 0; i < MAX_WORKERS; ++i) {
        if (!slots[i].id) {
            worker = &slots[i];
            break;
        }
    }
    if (!worker)
        return JS_NULL;
    worker->id = ++created;
    worker->busy = 1;
    worker->dispatch = JS_UNDEFINED;
    worker->deadline = web_milliseconds() + START_MS;
    worker->runtime = JS_NewRuntime();
    if (!worker->runtime || !grant(parent, worker))
        return release(parent, worker);
    JS_SetMaxStackSize(worker->runtime, STACK_LIMIT);
    JS_SetInterruptHandler(worker->runtime, interrupt, worker);
    JS_SetCanBlock(worker->runtime, false);
    JSContext *ctx = worker->ctx = JS_NewContext(worker->runtime);
    if (!ctx)
        return release(parent, worker);
    JS_SetContextOpaque(ctx, worker);
    web_block_compilation(ctx);
    if (!bootstrap(worker, parent, args))
        return release(parent, worker);
    size_t length;
    const char *source = JS_ToCStringLen(parent, &length, args[0]);
    if (!source) {
        release(parent, worker);
        return JS_EXCEPTION;
    }
    JSValue result = JS_EXCEPTION;
    if (length <= SOURCE_LIMIT)
        result = JS_Eval(ctx, source, length, "blob:worker", JS_EVAL_TYPE_GLOBAL);
    JS_FreeCString(parent, source);
    if (JS_IsException(result))
        return release(parent, worker);
    JS_FreeValue(ctx, result);
    return finish(parent, worker);
}

JSValue worker_step(JSContext *parent, JSValueConst self, int argc, JSValueConst *args) {
    (void)self;
    Worker *worker = argc == 1 || argc == 2 ? find(parent, args[0]) : NULL;
    if (!worker || worker->busy)
        return JS_NULL;
    if (++worker->turns > TURN_LIMIT || !grant(parent, worker))
        return release(parent, worker);
    worker->busy = 1;
    worker->deadline = web_milliseconds() + TURN_MS;
    JS_UpdateStackTop(worker->runtime);
    JSContext *ctx = worker->ctx;
    JSValue input[2] = {JS_NewInt32(ctx, argc - 1), JS_UNDEFINED};
    if (argc == 2) {
        input[1] = worker_receive(ctx, parent, args[1]);
        if (JS_IsException(input[1]))
            return release(parent, worker);
    }
    JSValue result = JS_Call(ctx, worker->dispatch, JS_UNDEFINED, 2, input);
    JS_FreeValue(ctx, input[1]);
    if (JS_IsException(result))
        return release(parent, worker);
    JS_FreeValue(ctx, result);
    return finish(parent, worker);
}

JSValue worker_stop(JSContext *parent, JSValueConst self, int argc, JSValueConst *args) {
    (void)self;
    Worker *worker = argc == 1 ? find(parent, args[0]) : NULL;
    if (worker) {
        if (worker->busy)
            worker->closed = 1;
        else
            release(parent, worker);
    }
    return JS_UNDEFINED;
}
