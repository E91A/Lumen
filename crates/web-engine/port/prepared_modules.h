#pragma once

JSValue web_prepared_module(JSContext *ctx, JSValueConst name) {
    JSAtom atom = JS_ValueToAtom(ctx, name);
    if (atom == JS_ATOM_NULL)
        return JS_EXCEPTION;
    JSModuleDef *module = js_find_loaded_module_by_name(ctx, atom);
    JS_FreeAtom(ctx, atom);
    return module ? JS_NewModuleValue(ctx, module) : JS_UNDEFINED;
}

JSValue web_import_names(JSContext *ctx, JSValueConst unit, int limit) {
    JSModuleDef *module = JS_VALUE_GET_PTR(unit);
    if (module->req_module_entries_count > limit)
        return JS_ThrowRangeError(ctx, "Too many dependencies");
    JSValue names = JS_NewArray(ctx);
    if (JS_IsException(names))
        return JS_EXCEPTION;
    for (int i = 0; i < module->req_module_entries_count; ++i) {
        JSReqModuleEntry *entry = &module->req_module_entries[i];
        if (!JS_IsUndefined(entry->attributes)) {
            JS_FreeValue(ctx, names);
            return JS_ThrowTypeError(ctx, "Import attributes are unavailable");
        }
        JSValue specifier = JS_AtomToString(ctx, entry->module_name);
        if (JS_IsException(specifier) ||
            JS_DefinePropertyValueUint32(ctx, names, i, specifier, JS_PROP_C_W_E) < 0) {
            JS_FreeValue(ctx, names);
            return JS_EXCEPTION;
        }
    }
    return names;
}
