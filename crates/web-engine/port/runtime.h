#pragma once
#include "prepared_modules.h"

size_t web_script_usage(const JSRuntime *runtime) {
    return runtime->malloc_state.malloc_size;
}
