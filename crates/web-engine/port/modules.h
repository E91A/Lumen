#pragma once
#include "quickjs.h"

JSValue page_dependencies(JSContext *, JSValueConst, int, JSValueConst *);
JSValue page_module(JSContext *, JSValueConst, int, JSValueConst *);
