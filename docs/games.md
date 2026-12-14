# Protected games

Lumen cannot run Riot Vanguard, Fortnite or the Windows Easy Anti-Cheat drivers. [Riot describes Vanguard](https://support.riotgames.com/en-us/riot/performance/what-is-vanguard) as a client accompanied by a kernel-mode driver. [Riot's VM policy](https://support.riotgames.com/en-us/riot/performance/error-van-138/) rules out playing in a VM. [Epic requires Easy Anti-Cheat for Fortnite](https://www.epicgames.com/help/c-34254770/c-37371353/a20611857?lang=en-US). Lumen does not load Windows kernel drivers, impersonate an approved platform, or change anti-cheat checks.

Opening **Games** with Ctrl + G on a standalone installation shows the support status. Lumen has no kernel interface that allows an imported app to install a driver or request a game launch on the host.

## Optional handoff from the Windows test helper

`python tools/launch.py --windows-tools` can offer the official Riot or Epic client installed on the Windows computer. This is separate from Lumen's native PE loader and requires a supported Windows installation. Omit the option for a standalone session. `--no-games` or `--offline` disables the handoff.

1. The helper looks in standard installation paths. It can list a candidate before verifying its publisher.
2. In Games, choose the client and confirm leaving Lumen. Close running applications first. Pending profile changes must save successfully.
3. A fixed exit code identifies the client. The guest supplies no executable path, URL, command line or installation instructions.
4. QEMU exits. A second confirmation appears on Windows with **No** selected. The helper verifies the file and expected Authenticode publisher before asking Windows to start it.

Tests simulate the decision and exit-code paths. They do not start a client, install an anti-cheat service or verify gameplay. Vendor support and a compatible graphics stack would be needed for native support.
