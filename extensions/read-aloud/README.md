# Read aloud

Adds a Listen button beside Quote on words selected in an answer. The words are spoken on this machine
by [OmniVoice](https://github.com/k2-fsa/OmniVoice) through
[mlx-audio](https://github.com/Blaizzy/mlx-audio), in Ukrainian or English. No text goes to a speech
service. It uses the shared [buttons on a selection](../../docs/extensions.md#buttons-on-a-selection)
and [blocks above the composer](../../docs/extensions.md#blocks-above-the-composer).

## Usage

- Select words in an answer and tap Listen. A small player appears above the composer: it says
  "Loading the voice model…" while the model starts and "Preparing…" while the next piece is made,
  then shows play and pause, the speed (1×, 1.25×, 1.5×, 1.75×, 2×, then 1× again) and close.
- After the last piece, play starts again from the beginning, from audio already made.
- A new Listen replaces what is being read. The player belongs to the page, not the conversation:
  switching sessions does not stop it.

## Configuration

One setting, `language` in `read-aloud.json` in the data directory: Ukrainian (`uk`, the default) or
English (`en`). The Read aloud row in the Extensions dialog (`details.tsx`) is the only way to change
it. English words inside Ukrainian text are read well with `uk`.

## Requirements

- A Mac with Apple silicon (MLX) and [`uv`](https://docs.astral.sh/uv/) on the server's `PATH`.
- The first start builds a Python 3.12 environment with `mlx-audio==0.6.10` in uv's cache and
  downloads `mlx-community/OmniVoice-bfloat16` (about 2 GB) into the Hugging Face cache. That takes
  minutes once; later starts take about 5 seconds.

## Behavior

- `server.ts` has two routes under `/api/extensions/read-aloud/http/`: `warm` starts the worker and
  answers once the model is loaded; `speak` takes `{ text }` (1 to 2000 characters) and answers a
  16-bit 24 kHz WAV.
- `server/voice.ts` runs `server/worker.py` under `uv run`, one JSON line per request, in the
  language the setting names.
- The worker paces each piece on the reference clip, as upstream OmniVoice does (mlx-audio paces on
  a fixed English phrase), then cuts the silence the model leaves at both ends — anywhere from none to
  most of a second — and puts a 0.25 s pause in its place, so pieces follow each other at one pace.
- The model holds about 2 GB while loaded and up to 5 GB while it speaks a long piece; the worker
  gives the freed buffers (about 4 GB) back to the system after every piece. It stops after 10 minutes
  without a request and starts again at the next Listen. A worker that dies fails the requests it had;
  the next Listen starts a new one.
- The browser (`web/chunks.ts`) splits the text at sentence ends and line breaks. The first piece
  takes sentences up to 60 characters, so the voice starts in a few seconds. Each later piece grows as
  long as, by a timing model of the voice (1.2 s plus 0.41 s per second of speech, 14 characters a
  second), every piece is made with a third to spare before the ones before it finish playing. Longer
  pieces cost less per second, so the pieces grow to 300 characters. `web/player.ts` asks for the
  next piece as soon as one arrives.
- The voice is cloned from `assets/voice.wav`, a 4-second clip of the "Гаська Шиян" preset of
  [HolosTTS](https://huggingface.co/patriotyk/HolosTTS) (MIT).

## Limits

- One voice: the voice, the idle time and the model are constants in `server/voice.ts`.
- The voice keeps the GPU busy about half the time it speaks (32 diffusion steps with guidance), so a
  Mac's fans may run during a long reading. Fewer steps or no guidance cost quality: at 0 guidance
  words go missing.
- The timing model was measured on an M4 Pro. A slower machine, or one short of memory, gets a
  silence between pieces now and then. Each piece starts with its own intonation.
- On a phone, playback is allowed by a silent clip played during the tap. A browser that still refuses
  says so in a toast.
