#include "console.h"
#include <mmsystem.h>

typedef struct {
    char riff[4];
    DWORD size;
    char wave[4];
    char fmt[4];
    DWORD format_size;
    WORD encoding;
    WORD channels;
    DWORD rate;
    DWORD bytes_per_second;
    WORD block;
    WORD bits;
    char data[4];
    DWORD bytes;
    short samples[4800];
} Tone;

static Tone note = {{'R', 'I', 'F', 'F'},
                    sizeof(Tone) - 8,
                    {'W', 'A', 'V', 'E'},
                    {'f', 'm', 't', ' '},
                    16,
                    1,
                    1,
                    24000,
                    48000,
                    2,
                    16,
                    {'d', 'a', 't', 'a'},
                    9600,
                    {0}};

void start(void) {
    if (!Beep(440, 200)) {
        PRINT("Sound unavailable. Enable app audio in Devices and try again.\r\n");
        ExitProcess(0);
    }
    Sleep(320);
    for (int i = 0; i < 4800; ++i) {
        const int phase = i % 48;
        note.samples[i] = (short)(((phase < 24 ? phase : 48 - phase) - 12) * 1700);
    }
    if (!PlaySoundA((LPCSTR)&note, NULL, SND_MEMORY | SND_NODEFAULT)) {
        ExitProcess(2);
    }
    Sleep(320);
    if (!MessageBeep(MB_OK)) {
        ExitProcess(3);
    }
    PRINT("Beep, PlaySound and MessageBeep were accepted.\r\n");
    ExitProcess(0);
}
