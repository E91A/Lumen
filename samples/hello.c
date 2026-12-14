#include "console.h"

void start(void) {
    PRINT("Hello from a Windows executable!\r\n");
    PRINT("One binary, two operating systems.\r\n");
    ExitProcess(0);
}
