#include "console.h"

static const char message[] = "32-bit Windows application running.\r\n";
static const char *volatile greeting = message;

void start(void) {
    print_bytes(greeting, (DWORD)sizeof(message) - 1);
    HANDLE heap = GetProcessHeap();
    unsigned *sum = HeapAlloc(heap, HEAP_ZERO_MEMORY, sizeof(*sum));
    if (sum == NULL)
        ExitProcess(1);
    for (unsigned i = 1; i <= 100; ++i)
        *sum += i;
    PRINT("Sum from 1 to 100: ");
    print_number(*sum);
    PRINT("\r\n");
    unsigned result = *sum;
    HeapFree(heap, 0, sum);
    ExitProcess(result == 5050 ? 0 : 2);
}
