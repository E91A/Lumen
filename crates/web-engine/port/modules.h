#pragma once
#include "quickjs.h"

#define MAX_MODULE_NAME 4096u

typedef struct {
    JSContext *owner;
    JSValue callback;
    uint32_t count;
} PageImports;

JSValue page_eval(JSContext *, JSValueConst, const char *, size_t, int);
JSValue page_prepare(JSContext *, JSValueConst, int, JSValueConst *);
JSValue page_module(JSContext *, JSValueConst, int, JSValueConst *);

void page_import(JSContext *, const char *, const char *, JSValue, JSValueConst, void *);
JSValue page_namespace(JSContext *, JSValueConst, int, JSValueConst *);
