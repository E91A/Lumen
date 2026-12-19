# Lumen

A small, experimental x86-64 operating system with its own Legacy BIOS and UEFI bootloaders, interactive boot menu, dual-boot installer, kernel, desktop, and Windows application runtime. The CPU executes compatible 32-bit and 64-bit Windows programs directly in user mode. Lumen implements a subset of Win32 and the Microsoft C runtime. **Most Windows software and hardware drivers still require functionality Lumen lacks.**

![Lumen desktop running in a virtual PC](docs/screens/desktop.png)

## Try it in QEMU

The Git repository contains source code. If you have just cloned it, follow [Build on Windows](docs/development.md#build-on-windows) to create the boot images and install the local test tools. A prepared copy with QEMU can start a disposable session from PowerShell with this command.

```powershell
python tools/launch.py --live
```

Lumen starts with 128 MiB of guest RAM and uses hardware acceleration where available. The VM has a virtual Ethernet card by default. Lumen connects when you visit a site or submit a search. Add `--offline` to leave the card out. No physical drives or saved profile are attached by `--live`.

## Start with the ISO

1. Attach `out/Lumen.iso` to an isolated x86-64 UEFI or Legacy BIOS virtual machine. Use 128 MiB of RAM, one modern CPU with NX and RDRAND, a standard VGA framebuffer, and a PS/2 keyboard and mouse. The test suite uses QEMU with EDK II (UEFI) and SeaBIOS (Legacy BIOS). The image is unsigned. Use a disposable VM whose firmware allows unsigned development images.
2. Boot the virtual optical drive. The **Lumen Boot Manager** appears with a 3-second countdown (press any key to pause, Up/Down to select, `F2` to toggle US/French keyboard layout, `Enter` to boot). Pick **Lumen Setup**, **Lumen (Try without installing)**, **Lumen (Safe graphics)**, or any detected Windows/Linux/other OS entry.
3. Press **Ctrl + E** for Files, open **Programs**, and double-click `stopwatch.exe`. Press **Ctrl + T**, type `greet.exe` and press Enter. Both applications run on Lumen. Press **Ctrl + Shift + Esc** to see running programs and memory use.
4. Press **Ctrl + B** for Browser, then **Ctrl + L**. Type a domain or search terms and press Enter. Eligible sites run scripts and load permitted resources automatically. The browser blocks known trackers. Select the green shield or press **Ctrl + I** on a web page to see which tracking rules matched or change page permissions. Choose **Work offline** to disconnect, or try the local unit converter. Read [browser capabilities and limits](docs/browser.md) before going online.

`out/Lumen.img` is the same setup environment on an 80 MiB hybrid BIOS/UEFI raw GPT disk. Attach it as a separate read-only virtual hard drive in place of the ISO. Both formats start independently of the tools in this directory under either UEFI or Legacy BIOS.

**Use a disposable virtual PC.** Physical machines are untested. Keep real disks, personal files and credentials out of the VM. Dual-boot installation into unallocated space on existing GPT and MBR test disks is supported (existing OS partitions are left untouched), but there is still no supported upgrade or password-recovery path. The kernel, web engine, drivers and file readers are under development.

## Keep a profile & dual boot

![Setup on the installer](docs/screens/setup.png)

- Add a blank virtual disk (at least 128 MiB) or an existing GPT/MBR disk with unallocated free space (at least 72 MiB, or 8 MiB if reusing an existing FAT32 ESP with space) alongside the installer. Use IDE, AHCI, NVMe or VirtIO block with 512-byte logical sectors. A VirtIO target must support cache flushes.
- Select **Install Lumen**. Verify the controller, size, install mode (**Blank drive**, **Dual GPT**, or **Dual MBR**), and target. Type `INSTALL` to confirm. Blank installs verify every sector is empty; dual-boot installs write strictly into unallocated space, coexist on existing FAT32 ESPs (backing up any prior `\EFI\BOOT\BOOTX64.EFI` to `\EFI\BOOT\PREVBOOT.EFI`), and preserve existing OS partitions and VBRs untouched.
- Choose **Set up my profile**. Set a unique passphrase of 12 to 96 printable ASCII characters. Re-enter it to confirm. Select the matching keyboard layout on later boots.
- Press **Ctrl + N** to write a note and **Ctrl + S** to save. Press **Ctrl + Alt + L** to lock. Use the power menu for a clean shutdown. Detach the installer before booting the new disk. On later boots, the Lumen Boot Manager auto-detects Lumen and other OSes (Windows Boot Manager, Linux/GRUB/systemd-boot, and BIOS partitions) across drives and supports optional custom entries in `\EFI\LUMEN\BOOT.CFG`.

Lumen encrypts an installed profile's notes, preferences and explicitly saved programs. The boot files remain readable. The password stays in Lumen. There is no external key file and no password reset. Losing the passphrase means losing access to the profile. See the [security model](docs/security.md).

## Use your own Windows programs

To check a file before opening it, select it on a drive in **Files** and use **Ctrl + I** or **Scan file**. Lumen compares files up to 4 MiB with a local signature list. A file with no match can still be unsafe. [How the check works](docs/security.md#file-checks-and-antivirus).

Attach a separate test drive containing trusted files before boot. Open Files and press **Ctrl + D**. Browse a supported FAT32, exFAT or NTFS volume. Press Space to inspect a file or Enter to open it. Review any private DLLs and choose **Run once**. On an installed system, **Save to Programs** keeps an encrypted copy independent of the source disk. The external drive is read-only to Files.

![An installed program library](docs/screens/saved-programs.png)

For command-line arguments, select the directory in Files, open Terminal and type `dir .` followed by a command such as `.\hello.exe`. Use `help` for commands and `mem` for page accounting. See the [tested Windows subset](docs/compatibility.md) for executable limits, supported APIs and known gaps.

## Optional Windows development tools

With Python 3.13 and Pillow installed, run `python tools/setup.py` once to prepare a private QEMU installation. Then run `python tools/launch.py --live` (or add `--firmware bios` for Legacy SeaBIOS) to try the desktop, or `python tools/launch.py` to use the 128 MiB file `out/Lumen-PC.img`. The latter starts Setup on first use and boots the installed system on later runs. **Start Lumen.cmd** is a shortcut for that command. Press [Ctrl + Alt + G](https://www.qemu.org/docs/master/system/keys.html) to release QEMU's mouse.

To create **Lumen - QEMU.cmd** on your own Windows desktop, run `python tools/desktop.py`. If the installed kernel differs from the current build, press Enter to try the latest live build or choose **2** to start your saved installation. The existing disk is never updated automatically.

The virtual PC uses Lumen’s own TCP/IP and TLS stack. Intel Ethernet is the default. Use `--native-network rtl8139` for Realtek or `--native-network virtio-net-pci` for VirtIO. **Open apps in Lumen.cmd** offers an optional Windows file picker and antivirus check. **Start with Windows tools.cmd** enables a separate text reader and an opt-in handoff to installed game clients on Windows. The ISO and installed system require none of those helpers.

## More information

- [Performance measurements and reproduction](docs/performance.md)
- [Kernel architecture, builds and tests](docs/development.md)
- [Hardware and device limitations](docs/hardware.md)
- [Protected games and vendor support](docs/games.md)
- [Design studies and original artwork](docs/design/prompts.md)
- [Third-party notices](docs/third-party.md)

After a release build, checksums are in `out/Lumen.iso.sha256` and `out/Lumen.sha256`. Compare them with `Get-FileHash out/Lumen.iso -Algorithm SHA256` or the corresponding raw image. These checks detect changes when the reference is trusted. The release is unsigned.
