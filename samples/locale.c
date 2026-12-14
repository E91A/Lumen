#include "console.h"

void start(void) {
    print_number(GetUserDefaultLCID());
    ExitProcess(0);
}
