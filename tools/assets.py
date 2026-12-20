from pathlib import Path
import font_atlas
import characters
import subprocess

from paths import ROOT, OUT

ASSETS = ROOT / "assets"
DEST = ASSETS / "generated"
FONTS = ASSETS / "fonts"
ART = ROOT / "tools/art"
STYLES = [
    (11, 630),
    (12, 480),
    (12, 620),
    (13, 465),
    (13, 625),
    (14, 470),
    (14, 620),
    (15, 520),
    (16, 620),
    (18, 660),
    (22, 660),
    (28, 670),
    (36, 630),
    (14, 450),
    (13, 500),
    (16, 440),
    (18, 445),
    (24, 420),
    (32, 490),
    (48, 500),
    (60, 500),
    (108, 185),
    (19, 355),
    (14, 380),
    (11, 455),
]
EXTRA = "…→←↑↓×÷−·—–‘’“”•✓⌘↵"
ALPHABET = "".join(map(chr, range(32, 127))) + "".join(map(chr, range(160, 256))) + EXTRA

def newer(inputs, outputs):
    return not all(p.is_file() for p in outputs) or (
        max(p.stat().st_mtime for p in inputs) > min(p.stat().st_mtime for p in outputs)
    )

def fonts():
    from PIL import ImageFont

    faces = []
    for i, (size, weight) in enumerate(STYLES):
        mono = i in (13, 14)
        path = FONTS / ("JetBrainsMono.ttf" if mono else "Inter.ttf")
        font = ImageFont.truetype(path, size)
        optical = 19 if i in (19, 20) else max(14, min(32, size))
        font.set_variation_by_axes([weight] if mono else [optical, weight])
        faces.append(font)
    (DEST / "type.bin").write_bytes(font_atlas.encode(faces, ALPHABET))
    characters.extended(faces[5], DEST)

def prepare():
    OUT.mkdir(exist_ok=True)
    DEST.mkdir(parents=True, exist_ok=True)
    glyphs = FONTS / characters.SOURCE
    if newer([Path(characters.__file__), glyphs], [DEST / "unicode.raw"]):
        characters.bitmap(glyphs, DEST)
    if newer(
        [
            Path(__file__),
            Path(characters.__file__),
            Path(font_atlas.__file__),
            *FONTS.glob("*.ttf"),
        ],
        [DEST / name for name in ("type.bin", "extended.bin", "metrics.bin")],
    ):
        fonts()
    inputs = [
        DEST / "unicode.raw",
        *ART.glob("*.rs"),
        ART / "Cargo.toml",
        ART / "Cargo.lock",
        *ASSETS.glob("identity/*"),
        *ASSETS.glob("programs/*.svg"),
        *ASSETS.glob("glyphs/*"),
        *ASSETS.glob("wallpapers/*"),
    ]
    outputs = [
        DEST / name
        for name in (
            "unicode.bin",
            "widths.bin",
            "wall0.rgb",
            "wall1.rgb",
            "wall2.rgb",
            "names.rs",
            "icons.rgba",
            "icons.pal",
            "symbols.a8",
            "symbols.rows",
        )
    ]
    outputs.extend(DEST / f"wall{i}.{kind}" for i in range(3) for kind in ("rows", "thumb"))
    outputs.extend(DEST / p.with_suffix(".ico").name for p in ASSETS.glob("programs/*.svg"))
    if newer(inputs, outputs):
        subprocess.run(
            [
                "cargo",
                "run",
                "--manifest-path",
                ART / "Cargo.toml",
                "--locked",
                "--offline",
                "--release",
                "--target-dir",
                ROOT / "target/art",
            ],
            cwd=ROOT,
            check=True,
        )

if __name__ == "__main__":
    prepare()
