#include "console.h"

void start(void) {
    LARGE_INTEGER before, after, rate;
    if (!QueryPerformanceFrequency(&rate) || !QueryPerformanceCounter(&before))
        ExitProcess(1);
    PRINT("Starting a 1 second timer...\r\n");
    Sleep(1000);
    if (!QueryPerformanceCounter(&after))
        ExitProcess(2);
    PRINT("Elapsed: ");
    print_number((unsigned)((after.QuadPart - before.QuadPart) * 1000 / rate.QuadPart));
    PRINT(" ms\r\n");
    ExitProcess(0);
}
