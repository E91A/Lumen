# Development

## Build on Windows

Use a 64-bit Windows development machine with Python 3.13 including Tk, Rust with Cargo and rustup, and Visual Studio C++ tools for x64 and x86 with the Windows SDK. The sample programs use both MSVC compilers. The renderer uses the x64 compiler, MASM and the linker. The freestanding kernel targets x86-64 UEFI. The build downloads no Windows system DLLs for the guest.

Run these commands in PowerShell in the repository root. The first preparation needs network access. The compiled dependencies and local QEMU installation stay outside version control.

```powershell
python -m pip install Pillow==12.1.1
rustup target add x86_64-unknown-uefi
rustup component add rustfmt clippy
cargo fetch --locked
cargo fetch --locked --manifest-path tools/art/Cargo.toml
cargo fetch --locked --manifest-path crates/page-wire/Cargo.toml
cargo fetch --locked --manifest-path crates/web-engine/Cargo.toml
cargo fetch --locked --manifest-path crates/internet/Cargo.toml
python tools/setup.py
python tools/assets.py
python tools/web_engine.py --fetch
python tools/build.py
python tools/launch.py --check
```

The usual build runs Cargo offline with the committed lockfiles. The artwork step produces the icon atlas, glyphs and wallpaper data. The renderer is compiled as a freestanding user program. A small host tool compiles only the bundled browser bindings into bytecode. The compiler and the guest share one pinned QuickJS-NG object file. The compiler never evaluates its input. Website and file scripts remain source text and run inside the guest. The build rejects unexpected executable imports and checks the images before writing `out/Lumen.img` and `out/Lumen.iso`. Use the ISO in a UEFI VM. The raw disk image has its own partition table. Keep both away from physical disks.

The Windows shortcut can be installed with `python tools/desktop.py`. It points at this checkout. Launching with `--live` excludes the saved virtual disk. Launching with `--installed` skips the build selection prompt. Do not copy `out/Lumen-PC.img` into a release or commit it.

## Architecture

| Layer | Responsibility |
| --- | --- |
| [Bootloaders](../crates/boot-common), [UEFI](../crates/boot-uefi), [BIOS](../crates/boot-bios) | Shared Boot ABI, PE32+ relocator, interactive boot menu, UEFI/BIOS OS discovery and chainloading, MBR/El Torito/VBE/E820 startup |
| [Boot and hardware](../src/hal) | Unified kernel entry (`lumen_boot_entry`), PCI, display, input, audio, storage and network devices |
| [CPU support](../src/arch) | Descriptor tables, page mappings, interrupts, faults, context changes and the scheduler clock |
| [Session](../src/session.rs) | Input dispatch, device polling, user processes, redraw and lifetime of the active profile |
| [Storage](../src/storage) and [profile](../src/profile) | Blank disk checks, setup, partition tables, filesystem readers, encrypted records and recovery |
| [Desktop](../src/desktop) and [drawing](../src/ui) | Windows, controls, application state, damage regions, fonts and pixels |
| [Windows compatibility](../src/compat) | PE loading, imports, relocation, private libraries, TLS callbacks and brokered Windows APIs |
| [Networking](../crates/internet) | Ethernet frames, DHCP, DNS, IPv4, TCP, HTTPS, request policy and response limits |
| [Page process](../crates/web-engine) and [display protocol](../crates/page-wire) | Document parsing, scripts, layout, image decoding, validated drawing and hit testing |
| [Host tools](../tools) | Reproducible inputs, sample compilation, QEMU, integration fixtures, checksums and packaging |

The safe library denies unsafe Rust. The freestanding binary owns hardware addresses and user mappings. A process receives private pages with explicit permissions. The browser has its own kernel interface and has no access to the Win32 broker. New calls must validate address ranges and lengths before copying guest data. New display commands need matching validation in the page protocol. Hardware code keeps DMA memory pinned while a device can access it.

## Development builds

After a complete build, `python tools/build.py --quick` rebuilds the kernel and boot media using the faster iteration profile. It reuses the existing compiled renderer and program catalog. Rebuild the renderer with `python tools/web_engine.py` after a change to the browser engine. Use a full build after changing assets, the sample programs or the media formatter. With `--quick --trace-apps` the guest reports per-frame measurements. Restore an ordinary release build before distributing images.

## Verification

`python tools/verify.py` checks formatting, builds the diagnostic and release images, runs library tests and static checks, verifies policy tests and boots disposable VMs. The full suite needs the .NET 8 SDK for an independent NTFS fixture and separately fetched TinyCC test programs. The test tools do not run the downloaded Windows programs on the host.

```powershell
python tools/ntfs_fixture.py --restore
python tools/tcc_fixture.py --fetch
python tools/verify.py --full --live
python tools/package.py
```

Omit `--live` to avoid the public HTTPS checks. Use `--built` only if both diagnostic and release images already match the sources. The full run exercises installation, recovery, direct Windows processes, graphical controls, web isolation, memory, sound, storage, display adapters, keyboard and mouse. Packaging checks the release, source and verification digests. It produces `out/Lumen-0.1.zip` and a SHA-256 file. Only allowlisted source, documentation, reports and standalone boot images belong in the archive.

## Changes

Keep one blank line between functions. Use scoped [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/) such as `fix(browser): restore focus after navigation`. Keep local tools, logs, personal files and VM disks outside Git.
