#pragma once
#include "quickjs.h"

JSValue page_character(JSContext *, JSValueConst, int, JSValueConst *);
JSValue page_encode_utf8(JSContext *, JSValueConst, int, JSValueConst *);
JSValue page_decode_utf8(JSContext *, JSValueConst, int, JSValueConst *);
