import argparse
import array
import io
import struct
import tempfile
import time
import wave
from pathlib import Path

from paths import OUT
from vm import AUDIO_CARDS, Guest

def read_pcm(recording):
    data = bytearray(recording.read_bytes())

    if len(data) >= 44 and data[:12] == b"RIFF\0\0\0\0WAVE" and data[36:44] == b"data\0\0\0\0":
        if data[12:20] != b"fmt \x10\0\0\0" or (len(data) - 44) % 4:
            raise AssertionError("Invalid or truncated RIFF header")
        struct.pack_into("<I", data, 4, len(data) - 8)
        struct.pack_into("<I", data, 40, len(data) - 44)
    with wave.open(io.BytesIO(data), "rb") as wav:
        if (wav.getframerate(), wav.getnchannels(), wav.getsampwidth()) != (48000, 2, 2):
            raise AssertionError("Unexpected output format")
        pcm = array.array("h", wav.readframes(wav.getnframes()))
    return pcm

def validate_audio(recording, card):
    pcm = read_pcm(recording)
    left = pcm[::2]
    right = pcm[1::2]
    if left != right:
        raise AssertionError("Output must be stereo with matching channels")
    start = next((i for i, p in enumerate(left) if abs(p) > 40), None)
    if start is None:
        raise AssertionError("Silent audio output")
    frequencies = []
    for offset in (1400, 9600):
        section = left[start + offset : start + offset + 4800]
        if len(section) != 4800:
            raise AssertionError("Truncated audio")
        crossings = sum(a <= 0 < b for a, b in zip(section, section[1:]))
        frequencies.append(crossings * 10)
    if not all(abs(actual - target) <= 20 for actual, target in zip(frequencies, (660, 880))):
        raise AssertionError(f"Unexpected frequencies {frequencies}")
    if len(left) < start + 18900 or not any(
        abs(p) > 40 for p in left[start + 18400 : start + 18900]
    ):
        raise AssertionError("Playback ended before the release of the final note")
    if any(abs(p) > 40 for p in left[start + 19900 :]):
        raise AssertionError("Sound continued beyond the requested duration")
    name = "chime.wav" if card == "hda" else f"chime-{card}.wav"
    with wave.open(str(OUT / name), "wb") as saved:
        saved.setparams((2, 2, 48000, 0, "NONE", "not compressed"))
        saved.writeframes(pcm[: 2 * (start + 20000)].tobytes())
    print(f"PASS  {card} stereo DMA at 48 kHz, measured tones {frequencies} Hz", flush=True)

def check(card, graphics):
    with tempfile.TemporaryDirectory(dir=OUT) as work:
        sound = Path(work) / "output.wav"
        with Guest(audio=sound if card != "off" else None, sound=card, graphics=graphics) as g:
            g.wait("DESKTOP ready", timeout=90)
            print(
                "  ".join(line for line in g.log().splitlines() if line.startswith("DEVICES")),
                flush=True,
            )
            if graphics == "vmware":
                g.wait("display=VMware SVGA II", timeout=2)
            if graphics == "virtio":
                g.wait("GPU virtio 2D ready", timeout=2)
            if card == "off":
                g.wait("switchable=true audio=false", timeout=2)
                print("PASS  sound disabled", flush=True)
                return
            g.wait("switchable=true audio=true", timeout=2)
            if card == "ac97":
                g.wait("output=Intel AC", timeout=2)
            else:
                g.wait("output=Intel HD Audio", timeout=2)
            g.key("ctrl", "spc")
            g.type_text("devices\n")
            g.wait("focus=Some(Devices)", timeout=16)
            time.sleep(0.6)
            if card == "hda":
                g.capture("devices" if graphics == "std" else f"devices-{graphics}")
            x, y = 1153, 655

            def click(left, top):
                nonlocal x, y
                g.move(left - x, top - y)
                x, y = left, top
                time.sleep(0.55)
                g.click()
                time.sleep(0.55)

            click(941, 352)
            g.wait("AUDIO playback=true", timeout=8)
            time.sleep(0.8)
            if card != "ac97":
                g.wait("AUDIO complete=true error=false", timeout=4)
            if card == "hda":
                g.wait("full_hd=true", timeout=2)
                for target, width, height in (
                    (907, 1920, 1080),
                    (796, 1600, 900),
                    (557, 1280, 720),
                ):
                    click(target, 269)
                    g.wait(f"DISPLAY mode={width}x{height}", timeout=12)
                    time.sleep(1.0)
                    name = f"devices-{graphics}-{width}x{height}"
                    g.capture(name)
                    dimensions = struct.unpack(">II", (OUT / f"{name}.png").read_bytes()[16:24])
                    if dimensions != (width, height):
                        raise AssertionError(f"Mode change failed: {dimensions}")
            click(435, 269)
            g.wait("DISPLAY mode=1024x768", timeout=10)
            time.sleep(0.7)
            g.capture("compact")
            with (OUT / "compact.png").open("rb") as f:
                dimensions = struct.unpack(">II", f.read(24)[16:])
                if dimensions != (1024, 768):
                    raise AssertionError(f"Mode change failed: {dimensions}")
            click(681, 269)
            g.wait("DISPLAY mode=1280x800", timeout=10)
            if "GPU stopped" in g.log() or "GPU timeout" in g.log():
                raise AssertionError(g.log()[-640:])
            print(f"PASS  {graphics} PCI inventory and display mode switch", flush=True)
        validate_audio(sound, card)

if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--sound", action="append", choices=AUDIO_CARDS)
    parser.add_argument("--graphics", default="std", choices=("std", "virtio", "vmware"))
    args = parser.parse_args()
    for selected in args.sound or AUDIO_CARDS:
        check(selected, args.graphics)
