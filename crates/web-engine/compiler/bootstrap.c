#include <fcntl.h>
#include <io.h>
#include <stdio.h>
#include <stdint.h>
#include <string.h>
#include "quickjs.h"
#include "policy.h"

static uint8_t input[1024 * 1024 + 1];

static int report(JSContext *ctx) {
    JSValue error = JS_GetException(ctx);
    const char *description = JS_ToCString(ctx, error);
    if (description) {
        fprintf(stderr, "%s\n", description);
        JS_FreeCString(ctx, description);
    }
    JS_FreeValue(ctx, error);
    return 1;
}

static int compile(JSContext *ctx, size_t count) {
    JSValue unit = JS_Eval(ctx, (const char *)input, count, "lumen:browser",
                           JS_EVAL_TYPE_GLOBAL | JS_EVAL_FLAG_COMPILE_ONLY);
    if (JS_IsException(unit))
        return report(ctx);

    size_t length = 0;
    uint8_t *code = JS_WriteObject(ctx, &length, unit,
                                   JS_WRITE_OBJ_BYTECODE | JS_WRITE_OBJ_STRIP_SOURCE |
                                       JS_WRITE_OBJ_STRIP_DEBUG);
    JS_FreeValue(ctx, unit);
    if (!code)
        return report(ctx);

    int ok = length && fwrite(code, 1, length, stdout) == length && fflush(stdout) == 0;
    js_free(ctx, code);
    return ok ? 0 : 1;
}

int main(void) {
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0)
        return 1;

    size_t count = fread(input, 1, sizeof(input), stdin);
    if (!count || count == sizeof(input) || !feof(stdin) || ferror(stdin) ||
        memchr(input, 0, count))
        return 1;

    JSRuntime *runtime = JS_NewRuntime();
    if (!runtime)
        return 1;
    if (!verify_compilation_policy(runtime)) {
        fprintf(stderr, "Browser string compilation check failed\n");
        JS_FreeRuntime(runtime);
        return 1;
    }
    JSContext *ctx = JS_NewContext(runtime);
    int status = 1;
    if (ctx) {
        status = compile(ctx, count);
        JS_FreeContext(ctx);
    }
    JS_FreeRuntime(runtime);
    return status;
}
