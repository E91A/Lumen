#define WIN32_LEAN_AND_MEAN
#define UNICODE
#define _UNICODE
#include <windows.h>

enum { TOGGLE = 1, SPLIT, RESET, HEARTBEAT };

static HWND clock_face, split_label, start_button;
static ULONGLONG started_at, accumulated;
static UINT_PTR timer;

static ULONGLONG elapsed(void) {
    return accumulated + (timer ? GetTickCount64() - started_at : 0);
}

static void pair(wchar_t *out, unsigned n) {
    out[0] = (wchar_t)(L'0' + n / 10);
    out[1] = (wchar_t)(L'0' + n % 10);
}

static void format_time(wchar_t *out, ULONGLONG ms) {
    DWORD n = (DWORD)((ms / 10) % 36000000);
    pair(out, n / 360000);
    out[2] = L':';
    pair(out + 3, n / 6000 % 60);
    out[5] = L':';
    pair(out + 6, n / 100 % 60);
    out[8] = L'.';
    pair(out + 9, n % 100);
    out[11] = 0;
}

static void update_face(void) {
    wchar_t time[12];
    format_time(time, elapsed());
    SetWindowTextW(clock_face, time);
}

static void action(HWND window, unsigned id) {
    switch (id) {
    case TOGGLE:
        if (timer) {
            accumulated = elapsed();
            KillTimer(window, timer);
            timer = 0;
            SetWindowTextW(start_button, L"Resume");
        } else {
            started_at = GetTickCount64();
            timer = SetTimer(window, HEARTBEAT, 50, NULL);
            SetWindowTextW(start_button, timer ? L"Pause" : L"Start");
        }
        break;
    case SPLIT: {
        wchar_t split[26] = L"Last split    ";
        format_time(split + 14, elapsed());
        SetWindowTextW(split_label, split);
        break;
    }
    case RESET:
        if (timer)
            KillTimer(window, timer);
        timer = 0;
        accumulated = 0;
        SetWindowTextW(split_label, L"Press Space to start or pause");
        SetWindowTextW(start_button, L"Start");
        break;
    }
    update_face();
}

static HWND button(HWND window, HINSTANCE app, int x, unsigned id, LPCWSTR caption) {
    DWORD style = WS_CHILD | WS_VISIBLE | (id == TOGGLE ? BS_DEFPUSHBUTTON : BS_PUSHBUTTON);
    return CreateWindowExW(0, L"BUTTON", caption, style, x, 159, 124, 40, window,
                           (HMENU)(INT_PTR)id, app, NULL);
}

static LRESULT CALLBACK receive(HWND window, UINT message, WPARAM w, LPARAM l) {
    switch (message) {
    case WM_CREATE: {
        HINSTANCE app = ((const CREATESTRUCTW *)l)->hInstance;
        DWORD style = WS_CHILD | WS_VISIBLE | SS_CENTER;
        clock_face = CreateWindowExW(0, L"STATIC", L"00:00:00.00", style, 35, 29, 396, 53, window,
                                     NULL, app, NULL);
        split_label = CreateWindowExW(0, L"STATIC", L"Press Space to start or pause", style, 35, 88,
                                      396, 27, window, NULL, app, NULL);
        start_button = button(window, app, 35, TOGGLE, L"Start");
        if (!clock_face || !split_label || !start_button ||
            !button(window, app, 171, SPLIT, L"Split") ||
            !button(window, app, 307, RESET, L"Reset"))
            return -1;
        return 0;
    }
    case WM_COMMAND:
        if (HIWORD(w) == BN_CLICKED)
            action(window, LOWORD(w));
        return 0;
    case WM_TIMER:
        if (timer && w == timer)
            update_face();
        return 0;
    case WM_CHAR:
        if (w == L' ')
            action(window, TOGGLE);
        if (w == L's' || w == L'S')
            action(window, SPLIT);
        if (w == L'r' || w == L'R')
            action(window, RESET);
        return 0;
    case WM_DESTROY:
        if (timer)
            KillTimer(window, timer);
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcW(window, message, w, l);
}

int WINAPI WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR args, int show) {
    (void)previous;
    (void)args;
    WNDCLASSEXW cls = {0};
    cls.cbSize = sizeof(cls);
    wchar_t title[64];
    if (!LoadStringW(instance, 201, title, ARRAYSIZE(title)))
        return 8;
    cls.hIcon = LoadIconW(instance, MAKEINTRESOURCEW(101));
    cls.hCursor = LoadCursorW(NULL, IDC_ARROW);
    if (!cls.hIcon || !cls.hCursor)
        return 9;
    cls.hInstance = instance;
    cls.lpszClassName = L"LumenStopwatch";
    cls.lpfnWndProc = receive;
    cls.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    if (!RegisterClassExW(&cls))
        return 1;
    HWND window = CreateWindowExW(0, cls.lpszClassName, title, WS_OVERLAPPEDWINDOW, CW_USEDEFAULT,
                                  CW_USEDEFAULT, 468, 290, NULL, NULL, instance, NULL);
    if (!window)
        return 2;
    ShowWindow(window, show);
    UpdateWindow(window);
    MSG message;
    for (;;) {
        BOOL result = GetMessageW(&message, NULL, 0, 0);
        if (result == -1)
            return 3;
        if (!result)
            return (int)message.wParam;
        TranslateMessage(&message);
        DispatchMessageW(&message);
    }
}
