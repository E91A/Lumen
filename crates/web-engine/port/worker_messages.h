#pragma once
#include "quickjs.h"

#define WORKER_MAILBOX 8u

typedef struct {
    uint8_t *bytes;
    size_t size;
} WorkerMessage;

typedef struct {
    WorkerMessage queued[WORKER_MAILBOX];
    size_t total;
    uint32_t count;
} WorkerMessages;

int worker_queue(JSContext *ctx, WorkerMessages *messages, JSValueConst data);
JSValue worker_receive(JSContext *ctx, JSContext *sender, JSValueConst data);
void worker_discard(JSContext *ctx, WorkerMessages *messages);
JSValue worker_frame(JSContext *ctx, const WorkerMessages *messages, uint32_t id, int delay,
                     int done);
