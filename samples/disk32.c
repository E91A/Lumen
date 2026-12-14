#include "console.h"

void start(void) {
    unsigned previous = 0, current = 1;
    volatile unsigned length = 25;
    for (unsigned i = 1; i < length; ++i) {
        const unsigned next = previous + current;
        previous = current;
        current = next;
    }
    PRINT("Fibonacci number 25 is ");
    print_number(current);
    PRINT(".\r\n");
    ExitProcess(current == 75025 ? 0u : 1u);
}
