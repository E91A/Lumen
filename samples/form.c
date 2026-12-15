#define WIN32_LEAN_AND_MEAN
#define UNICODE
#define _UNICODE
#include <windows.h>

enum { WIDTH = 101, HEIGHT, TOTAL, SWAP, RESET };

static unsigned changes;
static unsigned swaps;
static BOOL selection;

static HWND item(HWND parent, HINSTANCE instance, int id, const wchar_t *kind,
                 const wchar_t *caption, DWORD style, int x, int y, int w, int h) {
    return CreateWindowExW(0, kind, caption, WS_CHILD | WS_VISIBLE | style, x, y, w, h, parent,
                           (HMENU)(INT_PTR)id, instance, NULL);
}

static BOOL setup(HWND parent, HINSTANCE instance) {
    const DWORD field = WS_TABSTOP | ES_AUTOHSCROLL | ES_NUMBER;
    if (!item(parent, instance, 0, L"STATIC", L"Width (px)", 0, 34, 26, 207, 24) ||
        !item(parent, instance, 0, L"STATIC", L"Height (px)", 0, 257, 26, 207, 24) ||
        !item(parent, instance, WIDTH, L"EDIT", L"1920", field, 34, 56, 207, 38) ||
        !item(parent, instance, HEIGHT, L"EDIT", L"1080", field, 257, 56, 207, 38) ||
        !item(parent, instance, TOTAL, L"STATIC", L"", SS_CENTER, 34, 122, 430, 45) ||
        !item(parent, instance, 0, L"STATIC", L"Total pixels", SS_CENTER, 34, 165, 430, 23) ||
        !item(parent, instance, SWAP, L"BUTTON", L"Swap dimensions", WS_TABSTOP | BS_DEFPUSHBUTTON,
              34, 222, 207, 39) ||
        !item(parent, instance, RESET, L"BUTTON", L"Reset", WS_TABSTOP | BS_PUSHBUTTON, 257, 222,
              207, 39)) {
        return FALSE;
    }
    SendDlgItemMessageW(parent, WIDTH, EM_SETLIMITTEXT, 4, 0);
    SendDlgItemMessageW(parent, HEIGHT, EM_SETLIMITTEXT, 4, 0);
    return TRUE;
}

static UINT dimension(HWND parent, int id) {
    BOOL valid = FALSE;
    UINT n = GetDlgItemInt(parent, id, &valid, FALSE);
    return valid && n <= 9999 ? n : 0;
}

static void refresh(HWND parent) {
    UINT total = dimension(parent, WIDTH) * dimension(parent, HEIGHT);
    EnableWindow(GetDlgItem(parent, SWAP), total != 0);
    if (!total) {
        SetDlgItemTextW(parent, TOTAL, L"-");
        return;
    }
    wchar_t result[16];
    unsigned i = ARRAYSIZE(result) - 1;
    unsigned places = 0;
    result[i] = L'\0';
    do {
        if (places && places % 3 == 0)
            result[--i] = L',';
        result[--i] = (wchar_t)(L'0' + total % 10);
        total /= 10;
        ++places;
    } while (total);
    SetDlgItemTextW(parent, TOTAL, result + i);
}

static void edit_width(HWND parent) {
    HWND width = GetDlgItem(parent, WIDTH);
    SetFocus(width);
    SendDlgItemMessageW(parent, WIDTH, EM_SETSEL, 0, -1);
    DWORD from = 0, to = 0;
    SendMessageW(width, EM_GETSEL, (WPARAM)&from, (LPARAM)&to);
    selection = GetFocus() == width && GetParent(width) == parent && GetDlgCtrlID(width) == WIDTH &&
                from == 0 && to == (DWORD)GetWindowTextLengthW(width) &&
                SendMessageW(width, EM_GETLIMITTEXT, 0, 0) == 4;
}

static void command(HWND parent, WPARAM w) {
    unsigned id = LOWORD(w);
    if ((id == WIDTH || id == HEIGHT) && HIWORD(w) == EN_CHANGE) {
        ++changes;
        refresh(parent);
    } else if (id == SWAP && HIWORD(w) == BN_CLICKED) {
        unsigned width = dimension(parent, WIDTH);
        unsigned height = dimension(parent, HEIGHT);
        SetDlgItemInt(parent, WIDTH, height, FALSE);
        SetDlgItemInt(parent, HEIGHT, width, FALSE);
        ++swaps;
    } else if (id == RESET && HIWORD(w) == BN_CLICKED) {
        SetDlgItemInt(parent, WIDTH, 1920, FALSE);
        SetDlgItemInt(parent, HEIGHT, 1080, FALSE);
        edit_width(parent);
    }
}

static int verify(HWND parent) {
    wchar_t text[16];
    wchar_t expected[] = L"921,600";
    if (!selection || swaps != 2 || changes < 8 || dimension(parent, WIDTH) != 1280 ||
        dimension(parent, HEIGHT) != 720 ||
        GetDlgItemTextW(parent, TOTAL, text, ARRAYSIZE(text)) != ARRAYSIZE(expected) - 1)
        return 1;
    for (unsigned i = 0; i < ARRAYSIZE(expected); ++i)
        if (text[i] != expected[i])
            return 2;
    return 0;
}

static LRESULT CALLBACK handle(HWND parent, UINT message, WPARAM w, LPARAM l) {
    switch (message) {
    case WM_CREATE:
        if (!setup(parent, ((CREATESTRUCTW *)l)->hInstance))
            return -1;
        refresh(parent);
        return 0;
    case WM_COMMAND:
        command(parent, w);
        return 0;
    case WM_DESTROY:
        PostQuitMessage(verify(parent));
        return 0;
    }
    return DefWindowProcW(parent, message, w, l);
}

int WINAPI WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR args, int show) {
    (void)previous;
    (void)args;
    WNDCLASSW cls = {0};
    cls.hInstance = instance;
    cls.lpszClassName = L"PixelWindow";
    cls.hCursor = LoadCursorW(NULL, IDC_ARROW);
    cls.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    cls.lpfnWndProc = handle;
    if (!RegisterClassW(&cls))
        return 3;
    HWND window =
        CreateWindowExW(0, cls.lpszClassName, L"Image dimensions", WS_OVERLAPPEDWINDOW,
                        CW_USEDEFAULT, CW_USEDEFAULT, 500, 352, NULL, NULL, instance, NULL);
    if (!window)
        return 4;
    ShowWindow(window, show);
    UpdateWindow(window);
    edit_width(window);
    MSG message;
    for (;;) {
        BOOL result = GetMessageW(&message, NULL, 0, 0);
        if (result == -1)
            return 5;
        if (!result)
            return (int)message.wParam;
        TranslateMessage(&message);
        DispatchMessageW(&message);
    }
}
