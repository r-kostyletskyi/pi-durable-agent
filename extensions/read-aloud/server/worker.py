"""Speaks text with OmniVoice on MLX, one JSON line in and one out.

argv: the reference clip and what it says. stdin: {"id", "text", "language"} per line.
stdout: {"ready": true} once the model is loaded, then {"id", "wav"} (base64 16-bit WAV) or {"id", "error"}.
"""

import base64
import io
import json
import sys

# Libraries print while loading; only this protocol may reach stdout.
out = sys.stdout
sys.stdout = sys.stderr

import mlx.core as mx  # noqa: E402
import numpy as np  # noqa: E402
import soundfile as sf  # noqa: E402
from mlx_audio.tts import load  # noqa: E402
from mlx_audio.tts.models.omnivoice import create_voice_clone_prompt  # noqa: E402
from mlx_audio.tts.models.omnivoice.duration import RuleDurationEstimator  # noqa: E402

RATE = 24000
FRAMES_PER_SECOND = 25
# The pause after every piece: the model leaves anywhere from none to most of a second, so it is cut
# off and this put in its place, and the pieces follow each other at one pace.
PAUSE_S = 0.25


def say(message):
    out.write(json.dumps(message) + "\n")
    out.flush()


def trimmed(audio):
    """The audio from just before the first sound to just after the last, then the pause."""
    frame = RATE // 100
    energy = np.sqrt(np.convolve(audio**2, np.ones(frame) / frame, mode="same"))
    sound = np.where(energy > 0.05 * energy.max())[0]

    if len(sound) > 0:
        audio = audio[max(0, sound[0] - RATE * 40 // 1000) : sound[-1] + RATE * 80 // 1000]

    return np.concatenate([audio, np.zeros(int(RATE * PAUSE_S), dtype=audio.dtype)])


ref_audio, ref_text = sys.argv[1], sys.argv[2]
model = load("mlx-community/OmniVoice-bfloat16")
ref = create_voice_clone_prompt(ref_audio, tokenizer=model.audio_tokenizer, max_duration_s=10.0)
estimator = RuleDurationEstimator()
say({"ready": True})

for line in sys.stdin:
    request = json.loads(line)
    text = request["text"]

    try:
        # Paced on the reference clip, as upstream OmniVoice does; mlx-audio paces on a fixed English phrase.
        frames = estimator.estimate_duration(text, ref_text, ref.shape[0])
        result = next(
            model.generate(
                text=text,
                language=request["language"],
                ref_tokens=ref,
                ref_text=ref_text,
                duration_s=frames / FRAMES_PER_SECOND,
            )
        )
        wav = io.BytesIO()
        sf.write(wav, trimmed(np.array(result.audio)), RATE, format="WAV", subtype="PCM_16")
        say({"id": request["id"], "wav": base64.b64encode(wav.getvalue()).decode()})
    except Exception as error:
        say({"id": request["id"], "error": str(error)})
    finally:
        # MLX keeps about 4 GB of freed buffers for the next piece; the system needs them more, and the next
        # piece is no slower without them.
        mx.clear_cache()
