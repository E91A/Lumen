#include "console.h"

void start(void) {
    HANDLE file = CreateFileW(L"pocket.txt", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS,
                              FILE_ATTRIBUTE_NORMAL, NULL);
    if (file == INVALID_HANDLE_VALUE)
        ExitProcess(1);
    const char message[] = "Private file round trip: OK\r\n";
    DWORD size = sizeof(message) - 1;
    DWORD count = 0;
    if (!WriteFile(file, message, size, &count, NULL) || count != size)
        ExitProcess(2);
    CloseHandle(file);
    file = CreateFileW(L"pocket.txt", GENERIC_READ, 0, NULL, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL,
                       NULL);
    if (file == INVALID_HANDLE_VALUE || GetFileSize(file, NULL) != size)
        ExitProcess(3);
    HANDLE heap = GetProcessHeap();
    char *buffer = HeapAlloc(heap, HEAP_ZERO_MEMORY, size);
    if (!buffer || !ReadFile(file, buffer, size, &count, NULL))
        ExitProcess(4);
    CloseHandle(file);
    print_bytes(buffer, count);
    HeapFree(heap, 0, buffer);
    ExitProcess(count == size ? 0 : 5);
}
