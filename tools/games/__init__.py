from dataclasses import dataclass
import os
from pathlib import Path
import subprocess

from . import trust

@dataclass(frozen=True)
class Client:
    code: int
    bit: int
    name: str
    publisher: str
    file: str

    @property
    def status(self):
        return (self.code << 1) | 1

RIOT = Client(0x50, 1, "Riot Client", "Riot Games, Inc.", "RiotClientServices.exe")
EPIC = Client(0x51, 2, "Epic Games Launcher", "Epic Games, Inc.", "EpicGamesLauncher.exe")
CLIENTS = (RIOT, EPIC)

def locations(client):
    if client == RIOT:
        root = Path(os.environ["SystemRoot"]).anchor
        yield Path(root) / "Riot Games/Riot Client" / client.file
        for key in ("ProgramFiles", "ProgramFiles(x86)"):
            if key in os.environ:
                yield Path(os.environ[key]) / "Riot Games/Riot Client" / client.file
    elif client == EPIC:
        for key in ("ProgramFiles(x86)", "ProgramFiles"):
            if key in os.environ:
                for arch in ("Win64", "Win32"):
                    yield (
                        Path(os.environ[key])
                        / "Epic Games/Launcher/Portal/Binaries"
                        / arch
                        / client.file
                    )

def find(client):
    if os.name != "nt" or client not in CLIENTS:
        return None
    return next((path for path in locations(client) if trust.local_file(path)), None)

def installed():
    return sum(c.bit for c in CLIENTS if find(c))

def arguments(mask):
    if mask == 0:
        return []
    if mask not in (1, 2, 3):
        raise ValueError("Invalid game clients")
    return [
        "-device",
        "isa-debug-exit,iobase=0x505,iosize=1",
        "-fw_cfg",
        f"name=opt/lumen/games,string={mask}",
    ]

def complete(status, mask):
    client = next((c for c in CLIENTS if c.status == status and c.bit & mask), None)
    if client is None:
        return False
    path = find(client)
    if path is None:
        raise trust.TrustError(f"{client.name} is no longer installed in a standard folder.")
    with trust.locked(path):
        trust.verify(path, client.publisher, client.file)
        if trust.confirm(client.name, client.publisher, path):
            subprocess.Popen([str(path)], cwd=path.parent, close_fds=True)
    return True
