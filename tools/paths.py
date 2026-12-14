from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "out"
TOOLS = ROOT / ".tools"
TARGET = "x86_64-unknown-uefi"
EFI = ROOT / "target" / TARGET / "release" / "lumen.efi"
INSTALLER = OUT / "Lumen.img"
IMAGE = OUT / "Lumen-Lab.img"
MEDIA = ROOT / "target/release/lumen-media.exe"

CHECKS = OUT / "Lumen-checks.img"
