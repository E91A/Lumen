#pragma once
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

static __inline void print_bytes(const char *text, DWORD length) {
    DWORD written = 0;
    if (!WriteFile(GetStdHandle(STD_OUTPUT_HANDLE), text, length, &written, NULL) ||
        written != length) {
        ExitProcess(1);
    }
}

#define PRINT(literal) print_bytes((literal), (DWORD)(sizeof(literal) - 1))

static __inline void print_number(unsigned value) {
    char digits[10];
    DWORD start = sizeof(digits);
    do {
        digits[--start] = (char)('0' + value % 10);
        value /= 10;
    } while (value);
    print_bytes(digits + start, (DWORD)sizeof(digits) - start);
}
