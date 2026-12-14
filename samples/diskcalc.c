#include "console.h"

static const unsigned units[] = {7, 11, 5, 13, 9, 2, 1};
static const unsigned *volatile counts = units;

void start(void) {
    PRINT("Weekly totals\r\n\r\n");
    unsigned sum = 0;
    for (unsigned i = 0; i < ARRAYSIZE(units); ++i) {
        const unsigned n = counts[i];
        sum += n;
        PRINT("  Day ");
        print_number(i + 1);
        PRINT("     ");
        for (unsigned bar = 0; bar < n; ++bar)
            PRINT("#");
        PRINT("\r\n");
    }
    PRINT("\r\n  Total     ");
    print_number(sum);
    PRINT("\r\n");
    ExitProcess(sum == 48 ? 0u : 7u);
}
