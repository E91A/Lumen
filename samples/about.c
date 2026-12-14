#define WIN32_LEAN_AND_MEAN
#include <windows.h>

void start(void) {
    int answer = MessageBoxW(NULL, L"This window came from a Windows application.", L"Hello, Lumen",
                             MB_OK | MB_ICONINFORMATION);
    ExitProcess(answer == IDOK ? 0 : 1);
}
