"""Makes the announcer's lines with Kokoro, an open text-to-speech model, and a radio effect from ffmpeg.

Needs ffmpeg, kokoro-onnx and its two model files, kokoro-v1.0.onnx and voices-v1.0.bin:

    python make.py kokoro-v1.0.onnx voices-v1.0.bin [voice]

Writes the lines next to this script as 8-bit mu-law samples, 12000 per second, without a header.
"""

import pathlib
import subprocess
import sys

import numpy as np
from kokoro_onnx import Kokoro

LINES = {
    "go": "Round start. Good luck!",
    "planted": "The bomb has been planted!",
    "defused": "The bomb has been defused!",
    "attackers": "Attackers win!",
    "defenders": "Defenders win!",
}
RADIO = (
    "highpass=f=320,highpass=f=320,lowpass=f=3300,acompressor=threshold=-22dB:ratio=6:makeup=4,"
    "volume=7dB,asoftclip=type=tanh,loudnorm=I=-16:TP=-1.5"
)

model = Kokoro(sys.argv[1], sys.argv[2])
voice = sys.argv[3] if len(sys.argv) > 3 else "af_bella"
for name, text in LINES.items():
    sound, rate = model.create(text, voice=voice, speed=1.1, lang="en-gb" if voice[0] == "b" else "en-us")
    loud = np.flatnonzero(np.abs(sound) > 0.01)
    sound = sound[max(0, loud[0] - 400) : loud[-1] + 1500].astype("<f4")
    out = pathlib.Path(__file__).with_name(f"{name}.ulaw")
    command = ["ffmpeg", "-v", "error", "-y", "-f", "f32le", "-ar", str(rate), "-ac", "1", "-i", "-", "-af", RADIO]
    subprocess.run([*command, "-ar", "12000", "-f", "mulaw", str(out)], input=sound.tobytes(), check=True)
    print(name, out.stat().st_size)
