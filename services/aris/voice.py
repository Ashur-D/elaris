import base64
import json
import math
import subprocess
import sys
from pathlib import Path

import numpy as np
from piper_tts import PiperVoice, SynthesisConfig
from piper_tts.download_voices import download_voice


lines = {
    "Peek": "Peek takes the crown! Blink and you'll miss the knockout. Somebody get us an instant replay!",
    "Split View": "Split View takes the crown! Two panes, one champion. Now that's what I call a double knockout!",
    "Command palette": "Command Palette wins! Turns out there's a keyboard shortcut for winning the whole tournament.",
    "Pinned tabs": "Pinned Tabs takes the title! The referee tried to close the match, but the champion wouldn't budge.",
    "Hibernation": "Hibernation wins by knockout! Someone wake up the crowd. And the referee. And the champion.",
    "Spaces": "Spaces takes the crown! Our challenger is still looking for the ring in another dimension.",
    "Sidebar": "The Sidebar wins! It came out of nowhere. Well, technically, it came from the left.",
    "Tab archive": "Tab Archive wins! Just when we thought it was over, the comeback kid reopened the match.",
    "Shields": "Shields takes the title! Every single punch was blocked. Even the sponsors couldn't get through.",
    "Private window": "Private Window wins! A legendary performance. Unfortunately, there's no history of it.",
}


def encode(voice, text, limit=12):
    config = SynthesisConfig(sentence_silence=0.12, volume=0.9)
    chunks = voice.synthesize(text, syn_config=config)
    samples = np.concatenate([chunk.audio_int16_array for chunk in chunks])
    rate = voice.config.sample_rate
    duration = len(samples) / rate
    if not 0 < duration <= limit:
        raise ValueError(f"Unexpected announcement length: {duration:.2f}s")
    windows = np.array_split(samples.astype(np.float32), min(256, math.ceil(duration * 10)))
    rms = np.array([np.sqrt(np.mean(window**2)) for window in windows])
    if not rms.max():
        raise ValueError("Silent announcement")
    waveform = (255 * rms / rms.max()).astype(np.uint8)
    audio = subprocess.run(
        [
            "ffmpeg", "-v", "error", "-f", "s16le", "-ar", str(rate), "-ac", "1", "-i", "pipe:0",
            "-c:a", "libopus", "-application", "voip", "-ar", "48000", "-b:a", "32k", "-f", "ogg", "pipe:1",
        ],
        input=samples.astype("<i2").tobytes(), stdout=subprocess.PIPE, check=True, timeout=15,
    ).stdout
    return {
        "duration": duration,
        "waveform": base64.b64encode(waveform).decode(),
        "audio": base64.b64encode(audio).decode(),
    }


def main():
    folder = Path.home() / ".local/share/aris"
    model = "en_US-kathleen-low"
    if sys.argv[1:] == ["--reply"]:
        text = sys.stdin.read(351).strip()
        if not text or len(text) > 350:
            raise ValueError("Expected a short answer")
        voice = PiperVoice.load(folder / f"{model}.onnx")
        print(json.dumps(encode(voice, text, limit=30)))
        return
    folder.mkdir(parents=True, exist_ok=True)
    model = download_voice(model, folder)
    voice = PiperVoice.load(folder / f"{model}.onnx")
    clips = {name: encode(voice, text) for name, text in lines.items()}
    output = folder / "arena-voice.json"
    temp = output.with_suffix(".tmp")
    temp.write_text(json.dumps(clips))
    temp.replace(output)
    print(f"Prepared {len(clips)} voice notes in {output}")


if __name__ == "__main__":
    main()
