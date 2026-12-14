#define WIN32_LEAN_AND_MEAN
#define UNICODE
#define _UNICODE
#include <windows.h>

enum { ADD = 1, CLEAR = 2 };

static HWND label;
static unsigned count;

static void display(void) {
    wchar_t value[12];
    unsigned n = count;
    unsigned i = ARRAYSIZE(value) - 1;
    value[i] = L'\0';
    do {
        value[--i] = (wchar_t)(L'0' + n % 10);
        n /= 10;
    } while (n);
    SetWindowTextW(label, value + i);
}

static LRESULT CALLBACK handle(HWND window, UINT message, WPARAM w, LPARAM l) {
    switch (message) {
    case WM_CREATE: {
        const CREATESTRUCTW *create = (const CREATESTRUCTW *)l;
        label = CreateWindowExW(0, L"STATIC", L"0", WS_CHILD | WS_VISIBLE | SS_CENTER, 51, 94, 376,
                                42, window, NULL, create->hInstance, NULL);
        HWND up =
            CreateWindowExW(0, L"BUTTON", L"Count one", WS_CHILD | WS_VISIBLE | BS_DEFPUSHBUTTON,
                            51, 168, 180, 39, window, (HMENU)(INT_PTR)ADD, create->hInstance, NULL);
        HWND reset =
            CreateWindowExW(0, L"BUTTON", L"Reset", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON, 247, 168,
                            180, 39, window, (HMENU)(INT_PTR)CLEAR, create->hInstance, NULL);
        return (label && up && reset) ? 0 : -1;
    }
    case WM_COMMAND:
        if (LOWORD(w) == CLEAR)
            count = 0;
        else if (LOWORD(w) == ADD)
            ++count;
        else
            break;
        display();
        return 0;
    case WM_PAINT: {
        PAINTSTRUCT paint;
        HDC dc = BeginPaint(window, &paint);
        RECT title = {51, 26, 427, 58};
        RECT info = {51, 59, 427, 83};
        SetBkMode(dc, TRANSPARENT);
        DrawTextW(dc, L"Click counter", -1, &title, DT_SINGLELINE | DT_CENTER | DT_VCENTER);
        DrawTextW(dc, L"Press Space or use the buttons below.", -1, &info,
                  DT_SINGLELINE | DT_CENTER | DT_VCENTER);
        EndPaint(window, &paint);
        return 0;
    }
    case WM_CHAR:
        if (w == L' ') {
            ++count;
            display();
            return 0;
        }
        break;
    case WM_DESTROY:
        PostQuitMessage(count == 2 ? 0 : 1);
        return 0;
    }
    return DefWindowProcW(window, message, w, l);
}

int WINAPI WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR args, int show) {
    (void)previous;
    (void)args;
    WNDCLASSW cls = {0};
    wchar_t title[64];
    if (!LoadStringW(instance, 201, title, ARRAYSIZE(title)))
        return 8;
    cls.hIcon = LoadIconW(instance, MAKEINTRESOURCEW(101));
    cls.hCursor = LoadCursorW(NULL, IDC_ARROW);
    if (!cls.hIcon || !cls.hCursor)
        return 9;
    cls.hInstance = instance;
    cls.lpszClassName = L"CountWindow";
    cls.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    cls.lpfnWndProc = handle;
    if (!RegisterClassW(&cls))
        return 2;
    HWND window = CreateWindowExW(0, cls.lpszClassName, title, WS_OVERLAPPEDWINDOW, CW_USEDEFAULT,
                                  CW_USEDEFAULT, 480, 300, NULL, NULL, instance, NULL);
    if (!window)
        return 3;
    ShowWindow(window, show);
    UpdateWindow(window);
    MSG message;
    for (;;) {
        BOOL result = GetMessageW(&message, NULL, 0, 0);
        if (result == -1)
            return 4;
        if (!result)
            return (int)message.wParam;
        TranslateMessage(&message);
        DispatchMessageW(&message);
    }
}
