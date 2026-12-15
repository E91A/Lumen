# Windows executables

Lumen starts ordinary x86 and x64 machine code directly on the CPU. The disk, kernel, PE loader, ABI translation, app windows, terminal and scheduler belong to Lumen. On a virtual PC, QEMU supplies virtual hardware. The guest does not need a Windows installation, Windows DLL directory, Wine, a second guest OS or a per-application launcher.

![Three independent programs in Activity](screens/three-processes.png)

## Open a program

- In Files, double-click one of the nine built-in programs. Try `greet.exe` for console input or `stopwatch.exe` for a timer-driven GUI.
- For an external program, attach a supported test disk before startup. In Files press **Ctrl + D**, then browse to its folder. Press Space to preview the file. Enter opens it. Review its name and any private DLLs. **Cancel** is selected first. Press Tab, then Enter, to approve a compatible program.
- On an installed profile, **Save to Programs** or Ctrl + S in the preview/approval dialog saves an encrypted copy of that complete selection. It becomes available in Programs and search. Select it in Files and press Delete to remove the saved copy.
- In Terminal, `apps` lists available programs. `dir .` lists the folder selected in Files. Type a program name with arguments or use `.\program.exe -v` for the open drive folder. Quote filenames containing spaces. Ctrl + C stops the active console process.
- Ctrl + Shift + Esc opens Activity. Up to three Windows tasks can run at once. One can own the terminal input session. The browser has its own user process.

## Loading and isolation

The [PE specification](https://learn.microsoft.com/en-us/windows/win32/debug/pe-format) defines the format handled by [the loader](../src/compat/pe/mod.rs). Lumen checks x86 PE32 or x64 PE32+ Windows GUI and console images. It validates offsets, sizes, section permissions, entry points and data directories. It handles HIGHLOW / DIR64 relocations, a bounded collection of private DLLs, TLS templates and callbacks, named and ordinal private exports, and selected [Win32 resource types](https://learn.microsoft.com/en-us/windows/win32/menurc/resource-types). Unsupported imports are reported with the library and function when available.

The CPU runs 32-bit apps in compatibility mode and 64-bit apps in long mode, both at privilege level 3. App-specific import thunks invoke a checked syscall gate. Each process owns separate page tables and CPU, FPU, callback, timer and handle state. Kernel-mediated callbacks use validated user code and a private stack. The kernel regains control on timer ticks, service calls and faults. A sleeping GUI can wait for a message without spinning.

The loader freezes the selected EXE and up to four directly or transitively imported DLLs in the same folder. It never searches the system for DLLs. Private libraries cannot override protected system providers. The app and its DLLs share one address space and capabilities. Attach and detach notifications run in dependency order and reverse order respectively. See [DllMain](https://learn.microsoft.com/en-us/windows/win32/dlls/dllmain) and [Windows TLS](https://learn.microsoft.com/en-us/cpp/parallel/thread-local-storage-tls?view=msvc-170).

| Resource | Current limit |
| --- | --- |
| Frozen selection | 4 MiB including the dependency container |
| Mapped EXE and DLL area | 4 MiB total |
| Virtual application range | 12 MiB, 64 KiB-aligned base, must fit in the low 2 GiB or for x64 between 4 GiB and 512 GiB |
| Heap and thread stack | Up to 5 MiB and 1 MiB respectively, on demand |
| Threads and dynamic TLS | One thread, 64 TLS slots per process |
| Window | One top-level window, up to 16 child controls and 8 message timers |
| Private files | Up to four 8 KiB scratch files for an app, per run |

Actual capacity depends on free contiguous pages. Opening a program does not grant arbitrary drive, registry, network, clipboard, device or host access.

## What runs

| Test | Result covered |
| --- | --- |
| Bundled hello, primes, greet, about, pocket, clock, win32, sounds and stopwatch | Native entry, output, input, dialogs, private storage, clock, audio policy and UI |
| External MSVC x86 / x64 programs | Loading from FAT32, exFAT and NTFS, standard C startup, console input and formatted output |
| [Image dimensions](../samples/form.c) on x86 and x64 | Editable numbers, focus, selection, text limits, live calculations and commands from the keyboard and pointer |
| Counter windows and Stopwatch | Independent message dispatch, button clicks, painting, timers, closure and slot reuse |
| Compiler-generated thread data and stack samples | TLS initialization, callbacks, stack growth beyond 600 KiB with live heap data in both CPU modes. Tested x86 image bases also include 256 MiB and the last 12 MiB before 2 GiB |
| [TinyCC 0.9.27](https://bellard.org/tcc/) for Windows | Original cross-target executables and original `tcc.exe` with `libtcc.dll`, x86 and x64, help and version only |

![Windows stopwatch with a message timer](screens/stopwatch.png)

The [import registry](../src/compat/api.rs) is the authoritative list of recognized names. The [broker](../src/compat/broker) defines the supported behavior. Recognizing an import does not imply full implementation of every option or even that an invocation is supported. Common paths include console and process information, bounded memory and strings, time, TLS, [C runtime startup](https://learn.microsoft.com/en-us/cpp/c-runtime-library/crt-initialization?view=msvc-170), USER32 window creation, [message dispatch](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getmessagew), [timers](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-settimer), buttons, labels, single-line [edit controls](https://learn.microsoft.com/en-us/windows/win32/controls/about-edit-controls), GDI text, icons, strings and short opt-in sounds.

Unsupported areas include general install packages, arbitrary C++ and exception runtimes, managed .NET images, delay loading, forwarded private exports, arbitrary plugins, multithreaded applications, process creation, broad filesystem and registry access, COM, DirectX and Windows kernel drivers. A recognized but unavailable operation can stop a program with a diagnostic. Check [protected games](games.md) for anti-cheat limitations. Tests of a command-line help path establish that path only.

## Editing in an application

![A Windows program calculating the number of pixels in an image](screens/win32-form.png)

Click in a field to place the caret. Tab and Shift + Tab move between enabled tab stops. The arrow keys, Home and End move the caret. Hold Shift to select, or press Ctrl + A for the whole field. Backspace and Delete remove a selection or one character. Enter activates the default button from a field. Space activates the focused button.

Each control holds up to 128 UTF-8 bytes. Unicode calls use UTF-16 positions. Narrow calls use UTF-8 bytes. Selections stop at complete characters. The broker supports selected [text and selection messages](https://learn.microsoft.com/en-us/windows/win32/controls/edit-controls-text-operations), field limits, read-only and numeric input, and queued change and focus notifications. Password styling conceals the displayed text. The application still receives its contents. Multiline input, clipboard exchange, arbitrary window messages and full dialog management are unsupported.

## Build a test program

Run `python tools/form_test.py` after a build to compile the numeric form with MSVC for both architectures. The test opens each copy from a temporary FAT32 drive, compares the rendered controls, checks the application’s result and verifies that the drive stayed unchanged.

See [hello.c](../samples/hello.c), [counter.c](../samples/counter.c) and [stopwatch.c](../samples/stopwatch.c). The build uses the Windows SDK import libraries and compiles real Windows PE files. The samples do not invoke a private Lumen API. See [the development guide](development.md) to reproduce them or add a new compatibility test.
