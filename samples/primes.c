#include "console.h"

#define LIMIT 1000000
static unsigned char composite[LIMIT];

void start(void) {
    unsigned count = 0;
    for (unsigned i = 2; i < LIMIT; i++) {
        if (composite[i])
            continue;
        count++;
        if (i <= LIMIT / i) {
            for (unsigned k = i * i; k < LIMIT; k += i)
                composite[k] = 1;
        }
    }
    PRINT("Primes below 1,000,000: ");
    print_number(count);
    PRINT("\r\n");
    ExitProcess(count == 78498 ? 0 : 1);
}
