#pragma once
#include <stddef.h>
#include <stdint.h>

size_t web_receive(uint8_t *destination, size_t capacity);
size_t web_heap_limit(void);
uint64_t web_milliseconds(void);
void web_schedule(uint32_t delay);
int web_resource(const char *text, size_t length, uint32_t ticket);
__declspec(noreturn) void web_stop(uint32_t reason);
void clock_start(uint64_t epoch_ms);
extern uintptr_t __security_cookie;
