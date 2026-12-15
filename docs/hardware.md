# Hardware support

The verified machine is a QEMU x86-64 PC with EDK II firmware, a single virtual CPU, 128 or 256 MiB of RAM and either the setup image or a disk installed by Lumen. Small-memory live boots are covered in [performance](performance.md). The OS itself owns the CPU and devices after `ExitBootServices`. Physical hardware has not been validated.

## Platform and storage

- 64-bit UEFI, NX, a CPU providing usable RDRAND, an addressable graphics output framebuffer, PCI configuration registers, legacy PIC/PIT timing and a CMOS real-time clock set to UTC. The TCG tests use a Haswell-noTSX CPU model. Hardware-accelerated sessions use the host CPU through WHPX. Scheduling currently uses a single CPU.
- The [UEFI setup media](https://uefi.org/specs/UEFI/2.11/13_Protocols_Media_Access.html) boot from a FAT32 EFI System Partition or El Torito optical media. The kernel can start from the firmware-loaded image without a native optical driver.
- New installations create [GPT](https://uefi.org/specs/UEFI/2.11/05_GUID_Partition_Table_Format.html) headers and partition tables at both ends of a blank disk. A 64 MiB FAT32 ESP contains the EFI executable. A separate data region contains the profile. A target must have 512-byte logical sectors, be at least 72 MiB, and read as zero throughout. Formatting an existing filesystem and shrinking another OS are unsupported.
- The storage drivers check ranges before issuing transfers. Installation waits for the device to acknowledge cache flushes and verifies data. An interruption can leave an incomplete disk. Recreate a disposable test disk after an incomplete installation. Never point a testing tool at a physical disk.

| Test option | Guest implementation | Scope |
| --- | --- | --- |
| `--controller ide` | ATA PIO and PIIX bus-master DMA | Setup, profiles and file reads |
| `--controller sata` | [AHCI](https://www.intel.com/content/dam/www/public/us/en/documents/technical-specifications/serial-ata-ahci-spec-rev1-3-1.pdf) command and transfer tables | SATA disks on ports 0 through 7 |
| `--controller nvme` | [NVMe](https://nvmexpress.org/wp-content/uploads/NVM-Express-Base-Specification-Revision-2.1-2024.08.05-Ratified.pdf) controller and queues | Namespace 1 |
| USB mass storage | xHCI and [Bulk-Only Transport](https://www.usb.org/sites/default/files/usbmassbulk_10.pdf) | Read-only after Setup, LUN 0, 512-byte sectors |

Files can browse additional FAT32, [exFAT](https://learn.microsoft.com/en-us/windows/win32/fileio/exfat-specification) and [NTFS](https://learn.microsoft.com/en-us/windows/win32/devnotes/master-file-table) volumes read-only. Readers support whole volumes and selected MBR/GPT partitions. Files displays up to 128 items per folder, 16 nested folders and 16 drives. The readers reject unsupported metadata and bound chain traversal. NTFS support includes resident data, ordinary runs, update-sequence records and directory indexes. Sparse, compressed, attribute-list, reparse and EFS files are outside this subset. See [the NTFS format notes](https://github.com/libyal/libfsntfs/blob/main/documentation/New%20Technologies%20File%20System%20%28NTFS%29.asciidoc).

## Keyboard and pointer

Lumen supports PS/2 keyboard and wheel mouse input. The first compatible [xHCI](https://www.intel.com/content/dam/www/public/us/en/documents/technical-specifications/extensible-host-controler-interface-usb-xhci.pdf) controller can enumerate direct root-port devices at boot with up to eight slots. Tested controllers are QEMU xHCI and NEC xHCI. [USB HID boot keyboards and mice](https://www.usb.org/sites/default/files/documents/hid1_11.pdf) work with PS/2 disabled. Select US or French with F2 in Setup, or in Settings on the desktop. Hubs, hotplug and arbitrary HID report formats remain unsupported.

## Graphics

| Test option | PCI ID | Path | Verified modes |
| --- | --- | --- | --- |
| `--graphics std` | `1234:1111` | QEMU VGA, Bochs DISPI modesetting | Five live modes |
| `--graphics virtio` | `1af4:1050` | Modern Virtio GPU control queue, 2D resource, dirty rectangle transfers | Five live modes |
| `--graphics vmware` | `15ad:0405` | SVGA II register interface and update FIFO | Five live modes |
| `--graphics qxl` | `1b36:0100` | UEFI framebuffer | 1280 × 800 at boot |
| `--graphics cirrus` | `1013:00b8` | UEFI framebuffer | 1024 × 768 at boot |

**Devices** offers 1024 × 768, 1280 × 720, 1280 × 800, 1600 × 900 and 1920 × 1080 on the three modesetting drivers. Boot defaults to 1280 × 800 when available. The framebuffer reader also understands 1366 × 768 and several RGB/BGR pixel layouts. The two firmware paths have no guest QXL or Cirrus command engine. Mode changes last for this boot.

The compositor repaints damaged areas and uses a separate cursor tile. An idle desktop can sleep between timer events. Drawing and window composition are CPU work. The Virtio path uses two-dimensional commands. Lumen has no Direct3D, Vulkan, GPU compute or vendor-specific hardware acceleration.

## Audio

| Test option | Controller | Function |
| --- | --- | --- |
| `--sound hda` | Intel ICH9 HD Audio, `8086:293e` | Default, output-only QEMU codec |
| `--sound ich6` | Intel ICH6 HD Audio, `8086:2668` | Same output codec |
| `--sound ac97` | Intel ICH AC’97, `8086:2415` | PCM output |
| `--sound off` | None | No audio device |

Lumen owns the descriptor tables and stereo sample data. The drivers use signed 16-bit samples at 48 kHz. No input stream or microphone DMA is started by the guest. The default HDA device exposes only playback. Headless checks use a WAV sink, never speakers. AC’97 may report unavailable input voices when used with this playback-only sink.

App sound is a per-boot choice. Short clips are limited to 400 ms and app requests are rate limited. See [supported Windows calls](compatibility.md).

## Network

The kernel has DMA drivers for [Intel 82540EM](https://www.intel.com/content/dam/doc/manual/pci-pci-x-family-gbe-controllers-software-dev-manual.pdf) (`8086:100e`) and [Realtek RTL8139](https://people.freebsd.org/~wpaul/RealTek/spec-8139c%28160%29.pdf) (`10ec:8139`). A supported adapter on a standalone boot uses Lumen's own DHCP, DNS, IPv4, TCP and TLS stack. The Windows test helper attaches `e1000` by default. Choose `--native-network rtl8139` for Realtek, or `--offline` for no connection. Both adapters use QEMU user-mode networking with no incoming port forwards. The first submitted search or HTTPS visit starts the native network client.

`--windows-tools` selects a separate optional text reader with a private virtual hub or COM2 link. `--network e1000`, `--network rtl8139` and `--network serial` select that transport. No guest IP route is attached to the private hub. Windows owns its real network adapter and can report [Wi-Fi signal quality](https://learn.microsoft.com/en-us/windows/win32/api/wlanapi/ns-wlanapi-wlan_realtime_connection_quality) to this helper. The helper does not request SSIDs or change profiles.

Native Wi-Fi, Bluetooth, sound input, Windows driver packages, vendor GPU acceleration and a general [WDDM](https://learn.microsoft.com/en-us/windows-hardware/drivers/display/windows-vista-display-driver-model-design-guide) environment remain unsupported. A working virtual device proves compatibility with its tested virtual implementation.

Display and audio references include [QEMU VGA](https://www.qemu.org/docs/master/specs/standard-vga.html), [Virtio 1.3](https://docs.oasis-open.org/virtio/virtio/v1.3/virtio-v1.3.html), [QEMU SVGA](https://github.com/qemu/qemu/blob/master/hw/display/vmware_vga.c) and [QEMU HD Audio](https://github.com/qemu/qemu/blob/master/hw/audio/intel-hda.c).
