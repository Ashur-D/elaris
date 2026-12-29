import base64
import json
import math
import subprocess
import sys
from contextlib import redirect_stdout
from pathlib import Path

import numpy as np
from neutts import NeuTTSMini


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


def encode(voice, text, limit=12, speaker="amelia", language="en"):
    samples = voice.infer(text, speaker=speaker, language=language)
    rate = voice.sample_rate
    duration = len(samples) / rate
    if not 0 < duration <= limit:
        raise ValueError(f"Unexpected announcement length: {duration:.2f}s")
    windows = np.array_split(samples, min(256, math.ceil(duration * 10)))
    rms = np.array([np.sqrt(np.mean(window**2)) for window in windows])
    if not np.isfinite(rms).all() or not rms.max():
        raise ValueError("Silent announcement")
    # The voices were recorded at different volumes, so bring each clip to the same one without clipping.
    samples = samples * min(0.12 / np.sqrt(np.mean(samples**2)), 0.97 / np.abs(samples).max())
    waveform = (255 * rms / rms.max()).astype(np.uint8)
    audio = subprocess.run(
        [
            "ffmpeg", "-v", "error", "-f", "f32le", "-ar", str(rate), "-ac", "1", "-i", "pipe:0",
            "-c:a", "libopus", "-application", "voip", "-ar", "48000", "-b:a", "32k", "-f", "ogg", "pipe:1",
        ],
        input=samples.astype("<f4", copy=False).tobytes(), stdout=subprocess.PIPE, check=True, timeout=15,
    ).stdout
    return {
        "duration": duration,
        "waveform": base64.b64encode(waveform).decode(),
        "audio": base64.b64encode(audio).decode(),
    }


def main():
    folder = Path.home() / ".local/share/aris"
    model = folder / "neutts-mini-1"
    reply = sys.argv[1:2] == ["--reply"]
    if reply:
        text = sys.stdin.read(351).strip()
        if not text or len(text) > 350:
            raise ValueError("Expected a short answer")
    else:
        from huggingface_hub import snapshot_download

        snapshot_download(
            "neuphonic/neutts-mini-1", local_dir=model,
            allow_patterns=[NeuTTSMini.BACKBONE_FILE, NeuTTSMini.DECODER_FILE, "LICENSE", "japanese/*"],
        )
    with redirect_stdout(sys.stderr):
        voice = NeuTTSMini(backbone_repo=str(model), neural_engine="off", telemetry=False, seed=0)
    if reply:
        print(json.dumps(encode(voice, text, 30, *sys.argv[2:4])))
        return
    clips = {name: encode(voice, text) for name, text in lines.items()}
    output = model / "arena-voice.json"
    temp = output.with_suffix(".tmp")
    temp.write_text(json.dumps(clips))
    temp.replace(output)
    print(f"Prepared {len(clips)} voice notes in {output}")


if __name__ == "__main__":
    main()
