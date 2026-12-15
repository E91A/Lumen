#pragma once

extern void web_block_compilation(JSContext *);

static int policy_check(JSContext *ctx, const char *source) {
    JSValue result = JS_Eval(ctx, source, strlen(source), "lumen:policy", JS_EVAL_TYPE_GLOBAL);
    int ok = JS_IsBool(result) && JS_ToBool(ctx, result) == 1;
    JS_FreeValue(ctx, result);
    return ok;
}

static int verify_compilation_policy(JSRuntime *runtime) {
    static const char *allowed = "eval('40+2') === 42 && Function('return 42')() === 42";
    static const char *restricted =
        "(() => {"
        "const check = f => {try { f() } catch (error) {return error instanceof EvalError} return "
        "false};"
        "if (eval(42)!==42 || !check(()=>eval('1')) || !check(()=>(0,eval)('1'))) return false;"
        "for(const fn of [function(){},async function(){},function*(){},async function*(){}]){"
        "const build=fn.constructor;"
        "if(!check(()=>build('return 1')) || !check(()=>Reflect.construct(build,['return 1']))) "
        "return false;"
        "}"
        "return true;"
        "})()";
    JSContext *ctx = JS_NewContext(runtime);
    if (!ctx)
        return 0;
    int ok = policy_check(ctx, allowed);
    web_block_compilation(ctx);
    ok = ok && policy_check(ctx, restricted);
    JS_FreeContext(ctx);
    if (!ok)
        return 0;
    ctx = JS_NewContext(runtime);
    if (!ctx)
        return 0;
    ok = policy_check(ctx, allowed);
    JS_FreeContext(ctx);
    return ok;
}
