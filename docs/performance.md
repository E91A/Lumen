# Performance measurements

The default desktop shortcut gives QEMU 128 MiB of guest RAM. It selects [WHPX](https://www.qemu.org/docs/master/system/whpx.html) when available and uses TCG software emulation otherwise. The launcher prints the selected mode. A live desktop can also run with 96 MiB under the test configuration. Installation and a busy browser can need more contiguous memory.

## What the numbers mean

The kernel reports memory in active allocations, the resident EFI image and fixed boot and stack pages. It separately tracks the space reserved for future kernel allocations. This number excludes free pages, the virtual hardware and the host process. It cannot be used to infer QEMU’s Windows working set. The encrypted unlock path needs a contiguous 19 MiB allocation.

Elapsed times include emulation, device latency, logging and host scheduling. For each sample the harness sends a key through QEMU and waits for a guest marker. Startup here begins at the **Try without installing** selection, after the firmware and Setup have started. The application timing ends at the instrumented marker. Display and monitor latency are outside the measurement.

## Development comparison

Three TCG runs of the early live image were compared with an optimized development build on the same host. Both runs used the live desktop with audio and networking disabled. Values are medians. These are historical development measurements. The current build is measured again during full verification.

| Test | Early build | Optimized development build |
| --- | ---: | ---: |
| Active memory at desktop | 94,956 KiB | 21,492 KiB |
| Live selection to desktop | 400 ms | 75 ms |
| Open Files | 154 ms | 73 ms |
| Open Terminal | 196 ms | 74 ms |
| Run hello.exe | 110 ms | 22 ms |

## Browser input

The instrumented build with image SHA-256 `78f750b6db39e5b7aaa418d2986aa232e3fc9b3eac9f91683958b3dbe52380b7` ran three fresh 128 MiB sessions per row. Each session typed five letters in the focused field without submitting them. The live test used [Wikipedia](https://www.wikipedia.org/) and its own scripts. A field that already has focus receives text directly. Otherwise the test sends Tab until focus reaches an editable control.

| Site and QEMU mode | Median browser open | Median first site frame | Median keystroke | Slowest keystroke | Final page memory |
| --- | ---: | ---: | ---: | ---: | ---: |
| Local start page, WHPX | 63 ms | — | 19 ms | 26 ms | 2,632 KiB |
| Wikipedia, WHPX | 67 ms | 1,565 ms | 34 ms | 44 ms | 6,216 KiB |
| Wikipedia, TCG | 420 ms | 4,479 ms | 247 ms | 1,893 ms | 6,216 KiB |

Keystroke times pool the 15 measurements per row. Timing ends at a validated frame, which can include a page update. The first site frame can arrive before styles, images or scripts have finished loading. The software emulator was particularly slow during one input. These runs overlapped some other guest checks. Memory here covers the page process only. See the [wider page survey](browser-results.md) for peak memory on more sites.

## VirtIO graphics

With the same 128 MiB TCG configuration and no audio or network adapter, the active 1280 × 800 live desktop used 27,376 KiB with a dedicated full-HD transfer buffer and 19,280 KiB after the driver began sharing the compositor’s frame. That saves 8,096 KiB in these instrumented images. The comparison covered the Files window, pointer movement and cursor restoration. All pixels above the bottom panel matched across builds. The standard VGA driver used 19,272 KiB in the second run. [Hardware checks](hardware.md#virtio-devices) also exercise storage and network traffic on the same VM.

## Where memory goes

- The desktop keeps packed wallpaper rows, indexed artwork and shared glyphs. It redraws damaged rectangles. A small machine can decode just the visible area.
- An EXE commits its image and initial stack. Its private heap and stack grow in pages as needed. Closing a program returns its allocation.
- Browser navigation starts an isolated process. The loader compares complete code and read-only data pages with the built-in renderer after relocation. Identical pages share the immutable original. The start page used 2,388 KiB of private page process memory in six 128 MiB guest launches and navigations, down from 2,940 KiB on the same renderer with code sharing alone. A page grows its display buffer on demand.
- The native network client uses a 512 KiB control heap while enabled. The client checks the address and tracker rules before reserving another 5.5 MiB for a transfer. It releases that space after the TLS channel goes idle. Turning web access off releases both.
- A large compressed stylesheet is scanned with a 32 KiB sliding window. The selected rules, the compressed input and the DOM have separate limits. The window size describes the decompressor only.

## Reproduce

After [building the project](development.md), run the tests from PowerShell.

```powershell
python tools/performance_test.py --name current --trials 5
python tools/ram_test.py --ram 128 --ram 96 --web
python tools/build.py --quick --trace-apps
python tools/browser_benchmark.py --accel whpx --trials 3
python tools/browser_benchmark.py --accel whpx --live --trials 3
python tools/browser_benchmark.py --accel tcg --live --trials 3
python tools/build.py
```

The optional live browser test loads the public Wikipedia landing page and measures the time from each keypress to a validated frame. It stops before submitting the form. Internet latency, server content, cache behavior and the host's available CPU time can change the results. Results are saved under `out`. Keep launch, network, focus and typing measurements separate.
