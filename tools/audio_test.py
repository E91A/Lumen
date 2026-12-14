import argparse
from pathlib import Path
import tempfile
import time
import wave

from hardware_test import read_pcm
from paths import OUT
from vm import Guest

def inspect(recording, card):
    pcm = read_pcm(recording)
    left = pcm[::2]
    if left != pcm[1::2]:
        raise AssertionError("Mono input did not reach both output channels")

    index = 0
    observed = []
    for expected in (440, 500, 660, 880):
        while index + 4800 <= len(left):
            samples = left[index : index + 4800]
            index += 240
            if min(samples) >= -40 or max(samples) <= 40:
                continue
            edges = [i for i, (x, y) in enumerate(zip(samples, samples[1:])) if x <= 0 < y]
            if len(edges) < 20 or edges[-1] - edges[0] < 4200:
                continue
            hz = round(48000 * (len(edges) - 1) / (edges[-1] - edges[0]))
            if abs(hz - expected) <= 4:
                index += 4560
                observed.append(hz)
                break
        else:
            raise AssertionError(f"Missing {expected} Hz in {card} recording after {observed}")
    with wave.open(str(OUT / f"windows-audio-{card}.wav"), "wb") as saved:
        saved.setparams((2, 2, 48000, 0, "NONE", "not compressed"))
        saved.writeframes(pcm.tobytes())
    print(f"PASS  {card} Windows program audio, detected {observed} Hz", flush=True)

def check(card):
    with tempfile.TemporaryDirectory(dir=OUT) as directory:
        recording = Path(directory) / "app.wav"
        with Guest(audio=recording, sound=card) as g:
            g.wait("DESKTOP ready", timeout=90)
            g.key("ctrl", "t")
            g.type_text("sounds\n")
            g.wait("APP exit=sounds.exe code=0", timeout=10)
            if "AUDIO app playback" in g.log():
                raise AssertionError("Default mute bypassed")
            g.key("ctrl", "spc")
            g.type_text("devices\n")
            g.wait("focus=Some(Devices)")
            time.sleep(0.5)
            g.move(804 - 1153, 353 - 655)
            time.sleep(0.4)
            g.click()
            g.wait("AUDIO apps=true", timeout=5)
            mark = len(g.log())
            g.key("ctrl", "t")
            g.type_text("sounds\n")
            g.wait("APP exit=sounds.exe code=0", after=mark, timeout=16)
            time.sleep(1.0)
            if g.log()[mark:].count("AUDIO app playback") != 3:
                raise AssertionError(g.log()[-640:])
        inspect(recording, card)

if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--sound", action="append", choices=("hda", "ac97", "ich6"))
    for name in parser.parse_args().sound or ("hda", "ac97"):
        check(name)
