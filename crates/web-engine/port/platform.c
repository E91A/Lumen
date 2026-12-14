#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include "channel.h"

uintptr_t __security_cookie;
int _fltused = 0x9875;
static uint64_t base_ms, started;

void clock_start(uint64_t epoch_ms) {
    started = web_milliseconds();
    base_ms = epoch_ms;
}

static BOOL WINAPI frequency(LARGE_INTEGER *value) {
    value->QuadPart = 1000;
    return TRUE;
}

static BOOL WINAPI counter(LARGE_INTEGER *value) {
    value->QuadPart = (LONGLONG)web_milliseconds();
    return TRUE;
}

static DWORD WINAPI timezone_utc(TIME_ZONE_INFORMATION *value) {
    ZeroMemory(value, sizeof(*value));
    return TIME_ZONE_ID_UNKNOWN;
}

static void WINAPI read_utc(SYSTEMTIME *value) {

    uint64_t instant = web_milliseconds() - started + base_ms;
    ZeroMemory(value, sizeof(*value));
    CopyMemory(value, &instant, sizeof(instant));
}

static BOOL WINAPI convert_utc(const SYSTEMTIME *snapshot, FILETIME *result) {
    uint64_t instant;
    CopyMemory(&instant, snapshot, sizeof(instant));
    uint64_t ticks = (instant + UINT64_C(11644473600000)) * 10000;
    result->dwLowDateTime = (DWORD)ticks;
    result->dwHighDateTime = (DWORD)(ticks >> 32);
    return TRUE;
}

BOOL(WINAPI *__imp_QueryPerformanceFrequency)(LARGE_INTEGER *) = frequency;
BOOL(WINAPI *__imp_QueryPerformanceCounter)(LARGE_INTEGER *) = counter;
DWORD(WINAPI *__imp_GetTimeZoneInformation)(TIME_ZONE_INFORMATION *) = timezone_utc;
void(WINAPI *__imp_GetSystemTime)(SYSTEMTIME *) = read_utc;
BOOL(WINAPI *__imp_SystemTimeToFileTime)(const SYSTEMTIME *, FILETIME *) = convert_utc;

__declspec(noreturn) void abort(void) {
    web_stop(7);
}
