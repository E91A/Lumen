#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdio.h>

static __declspec(thread) volatile int sequence = 41;
static __declspec(thread) volatile unsigned empty[64];

int main(void) {
    if (sequence != 41 || empty[63] != 0)
        return 1;
    DWORD slot = TlsAlloc();
    if (slot == TLS_OUT_OF_INDEXES)
        return 2;
    SetLastError(ERROR_INVALID_FUNCTION);
    if (TlsGetValue(slot) != NULL || GetLastError() != ERROR_SUCCESS)
        return 3;
    int local = ++sequence;
    if (!TlsSetValue(slot, &local) || TlsGetValue(slot) != &local)
        return 4;
    empty[63] = (unsigned)*(int *)TlsGetValue(slot);
    if (!TlsFree(slot))
        return 5;
    printf("Static initializer + 1 = %d\n", sequence);
    printf("Per-thread value = %u\n", empty[63]);
    return empty[63] == 42 ? 0 : 6;
}
