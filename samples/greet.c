#include "console.h"

void start(void) {
    WCHAR input[64];
    DWORD count = 0;
    HANDLE output = GetStdHandle(STD_OUTPUT_HANDLE);
    PRINT("What is your name? ");
    if (!ReadConsoleW(GetStdHandle(STD_INPUT_HANDLE), input, 64, &count, NULL))
        ExitProcess(1);
    PRINT("Welcome, ");
    if (!WriteConsoleW(output, input, count, &count, NULL))
        ExitProcess(2);
    ExitProcess(0);
}
