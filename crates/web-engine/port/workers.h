#pragma once
#include "quickjs.h"

void worker_limits(JSInterruptHandler *check, size_t limit);
JSValue worker_open(JSContext *, JSValueConst, int, JSValueConst *);
JSValue worker_step(JSContext *, JSValueConst, int, JSValueConst *);
JSValue worker_stop(JSContext *, JSValueConst, int, JSValueConst *);
