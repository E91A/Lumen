# Security model

Use an isolated test VM with replaceable data. Lumen is experimental, unsigned and unaudited. It has no production secure-boot chain, kernel driver ecosystem, comprehensive antivirus, signed update service, trusted storage rollback counter or recovery service. A malicious host, firmware, boot image or device is outside its protections. The testing tools deliberately avoid passthrough of physical disks and host shares.

## Boot and installation

- The UEFI startup code checks the EFI file against its medium's SHA-256 record. The optional helper checks a private image snapshot against its adjacent checksum. An attacker who can replace both data and checksums can bypass these checks. Use a trusted release and an isolated VM.
- Setup accepts a separate, zero-filled test drive after explicit confirmation. A fast initial eligibility check is followed by a full read before the first write. A read error or any existing content stops installation. A write failure after copying begins can leave a partly initialized disk.
- A supported source of CPU randomness is required for installation, encrypted saves and TLS. The kernel uses [getrandom](https://docs.rs/getrandom/0.4.4/getrandom/) with its RDRAND backend. The test tools select a CPU model with usable hardware-random instructions. No time-based substitute is used for storage keys.
- Only use trusted virtual hardware. The kernel checks the ranges and responses it processes, including VirtIO request ownership. It has no IOMMU isolation for DMA. A malicious device or hypervisor could read or change guest memory.
- **Never install a diagnostic or lab disk as a personal system.** The lab profile is disposable and unencrypted. The packaged setup images use the standalone installation path.

## Encrypted profiles

Lumen derives a 256-bit key using Argon2id with 19 MiB, two passes and one lane. The installer's independently generated disk identifier supplies a public salt. See the [OWASP Argon2id guidance](https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html). Key derivation holds a reserved contiguous workspace only while needed. The password buffer and scratch blocks are wiped after use. Pick a long, unique passphrase. Anyone with the disk can attempt offline guesses.

Two alternating encrypted slots hold the notes, settings and program catalog. Each uses [XChaCha20-Poly1305](https://docs.rs/chacha20poly1305/0.10.1/chacha20poly1305/) with a fresh 24-byte nonce, authenticated disk and slot metadata, and a generation number. Loading chooses the newest authentic copy. Interruptions can leave only the previous generation readable. Replacing the whole disk with an older consistent snapshot can roll back all changes.

An installed profile can store up to eight 4 MiB program snapshots depending on disk size, including their private DLLs. A separate program key is derived with [HKDF](https://www.rfc-editor.org/rfc/rfc5869.html). Each saved file binds the slot, disk, size and name to its authenticated ciphertext. Read-back precedes the journal update. Removal drops the reference. It does not securely erase all historical disk sectors.

**Scope** includes the saved profile and program copies. The EFI partition, disk structure and original external files are outside it. Lock suspends the interactive session, clears the disk key, closes page execution and requires the passphrase again. Session content can remain in RAM. Shutdown is the appropriate end of a shared session. There is no password recovery mechanism.

## Applications

- The kernel gives each user process its own page tables, register state, floating-point state, handles and buffers. Mappings distinguish read-only data, writable non-executable data, executable code and unmapped gaps. The supervisor uses write protection and NX. Diagnostics exercise real CPU faults on forbidden accesses.
- While an application or the web renderer runs, its page tables omit ordinary kernel memory and device mappings. A shared, supervisor-only entry area contains one code page, two read-only configuration and interrupt pages, and two 16 KiB stacks with unmapped guards. The [entry code](../src/arch/traps.S) switches page tables before returning to the main kernel. This also lets a 32-bit image use a low virtual address when the kernel is using the same address for physical RAM. See the [x86 paging reference](https://www.intel.com/content/www/us/en/developer/articles/technical/intel-sdm.html) and [background on page table isolation](https://docs.kernel.org/arch/x86/pti.html).
- `python tools/kernel_test.py` checks the mappings at 96, 128 and 256 MiB. It distinguishes a protected entry address from an unmapped kernel address and exercises the stack guard and non-executable stack. These tests are limited to the supported single-CPU setup. Side-channel resistance has not been evaluated.
- The [PE reader](https://learn.microsoft.com/en-us/windows/win32/debug/pe-format) checks headers, sections, ranges, relocation blocks, TLS, resource records, imports and supported subsystems. Kernel drivers, writable executable pages and unsupported formats are refused. Private dependencies come from a frozen selection in the executable's directory. System providers cannot be replaced with a sibling DLL. See [Microsoft's DLL search guidance](https://learn.microsoft.com/en-us/windows/win32/dlls/dynamic-link-library-security).
- The review dialog defaults to Cancel. A click on Run once authorizes the checked bytes for that launch. The broker checks every API request against the linked image set, validates user ranges, and schedules callbacks back in user mode. There is no general Win32 access to raw disks, the desktop's profile, host processes, drivers or sockets. Application scratch files are limited and private.
- Closing an app returns its backing to the kernel. A process must receive initialized pages before they become visible to it. The page renderer has a separate, smaller interface. See [browser isolation](browser.md).

### File checks and antivirus

The guest blocks 6,167 exact SHA-256 matches. These include [6,158 unique hashes published by ESET](third-party.md#file-signatures). The [supplemental list](../assets/security/signatures.rs) contains seven executable indicators from [CISA AA24-131A, Table 7](https://www.cisa.gov/sites/default/files/2024-07/aa24-131a-joint-csa-stopransomware-black-basta_2.pdf#page=6), a Truebot indicator from [CISA AA23-187A](https://www.cisa.gov/sites/default/files/2023-07/aa23-187a-increased-truebot-activity-infects-us-and-canada-based-networks_1.pdf#page=21), and the [digest](https://github.com/Yassine-ElJide/malware-analysis-lab/blob/main/reports/eicar-example.md) of the standard [EICAR test file](https://www.eicar.org/download-anti-malware-testfile/). No malware samples are included. The table has no automatic updates and altered files can evade exact matching. **Verify files** compares program digests and authenticated storage. A matching checksum cannot establish that an application is safe.

In **Files**, press **Ctrl + D** to browse a drive. Select one file of up to 4 MiB, then press **Ctrl + I** or choose **Scan file**. Lumen reads it locally, checks its SHA-256 and releases the temporary copy. The scan does not execute, approve, modify or upload the file. The result covers only the selected bytes. Text and HTML from a drive also go through the filter before preview or opening. The loader rechecks the selected program and private libraries separately.

![Offline scan of an example program](screens/scan-program.png)

The optional Windows picker, `--app` import path and build-time extras ask [AMSI](https://learn.microsoft.com/en-us/windows/win32/api/amsi/nf-amsi-amsiscanbuffer) to scan the entire selected executable on the development computer. Only the [clean or not-detected results](https://learn.microsoft.com/en-us/windows/win32/api/amsi/ne-amsi-amsi_result) are accepted. Scan errors and ambiguous verdicts stop import. Files opened directly in the OS receive **no Windows antivirus scan**. The host checks rely on its trusted software and installed provider. Only run programs you trust.

## Public web access

Browser connects on the first visit or submitted search. Public pages may execute scripts and contact permitted third parties without a prompt. The page process has no direct network or file access. The kernel checks destinations, origin, policy, content types, resource budgets and [tracking rules](browser.md#tracking-protection). Local HTML starts with scripts disabled and has no web access. **Work offline** disconnects Browser. The launcher’s `--offline` option removes network access for the entire VM session.

The bundled tracker list is a snapshot. Detection can miss first-party collection or block a required resource. Assume that any permitted service can observe requests. Use public pages and keep credentials out of the guest.
