# Dictation

Adds a mic to the composer. The browser records with `MediaRecorder`, resamples to 16 kHz mono
16-bit PCM and posts it to this server's own routes, which transcribe it with `transcribe-cpp` (a
Handy whisper or parakeet GGUF on Metal). No audio goes to an external speech service. It uses the
shared [composer slot](../../docs/extensions.md#composer-items).

## Usage

- Tap the mic to start recording, tap again to stop. The words go into the box at the caret, with a
  space only where words would touch and a capital on a sentence's first word (`web/insert.ts`). It
  never sends.
- A short rising tone marks the start of a recording and a falling one its end (`web/beep.ts`, Web
  Audio). The tone follows listening, not the text; transcription finishes later and says nothing.
- Unmounting the mic (leaving the app, turning the extension off) drops a recording in flight.
  Switching sessions while the mic stays mounted sends the finished text to the current composer, not
  necessarily the session where recording began.
- Microphone access needs a secure context (HTTPS or localhost), `MediaRecorder` and the browser's
  media-devices API. In an unsupported browser the mic stays visible and shows an error when pressed.
  A remote browser still needs a connection to this server.

## Configuration

Three settings in `dictation.json` in the data directory. The Dictation row in the Extensions dialog
(`details.tsx`) is the only way to change them; there are no environment variables.

- `language`: Auto, English or Ukrainian. The default is `uk`; `auto` passes no hint, so the model
  detects it. A parakeet knows only the languages its name says (`parakeet-unified-en` is English
  only) and refuses any other with the languages it has; Ukrainian needs a whisper.
- `model`: `null` for the first Handy GGUF found, else an absolute `.gguf` path. The dropdown lists
  the whisper and parakeet GGUFs under `~/.cache/huggingface/hub` with names and sizes, the
  `large-v3-turbo` `Q8_0` first, and says so when there is none.
- `idleMinutes`: 0 to 1440, default 10. The model (about 900 MB with Metal) loads when a recording
  starts and unloads after this many minutes without a dictation; `0` unloads it as soon as the
  dictation that needed it ends.

A file written before `model` and `idleMinutes` existed still reads, taking their defaults.

## Behavior

- `server.ts` holds the model, the routes (`warm`, `audio`, `transcribe` under
  `/api/extensions/dictation/http/`) and the actions `settings` and `saveSettings`, which validate
  every field with the rules the file is read with. The three routes are actions too, for the
  native client, which reaches the server through actions only. `details.tsx` asks for them only while the
  extension is installed and on.
- Audio arrives in numbered parts of 300 000 bytes, joined in number order and refused past 32 MiB.
  Unfinished uploads older than ten minutes are discarded when another part arrives. Anything under
  0.35 s is a tap, not a word.
- A failed model load is tried again at the next dictation. A chosen model whose file is gone says
  which path it wanted.

## Native client

`native/` draws the mic beside Send and the Extensions dialog's page, as `web.tsx` and `details.tsx` do.

- **Recording** on macOS and iOS is an AudioQueue (`native/src/queue.rs`) at 16 kHz mono 16-bit, so nothing is
  resampled here; another queue plays web's two tones. A thread reads the microphone and stops by itself at the
  server's 32 MiB cap. It then sends the parts and asks for the text through the `audio` and `transcribe` actions.
- **Not Rune's voice unit** (`rune::media::voice`): on macOS it took about 1.1 s to start, so the first words were
  lost, and on iOS it rebuilds at every route change while each rebuild posts the next one, so a take kept about
  one second in six. The queue has no echo cancellation: the start tone can reach the recording.
- **Elsewhere** (Windows, Linux, Android) Rune has no voice unit at all, so `native/src/stream.rs` records through
  Rune's plain `AudioInputStream` (WASAPI on Windows) at 16 kHz mono, resampled by the OS, and plays the tones on an
  `AudioOutput`. No echo cancellation either; without an output device the tones are skipped.
- **The words** go in at the caret by `web/insert.ts`'s rules (`native/src/insert.rs`), in whichever
  conversation is open when they come, as one undo step. Opening the home page drops a recording
  unsent, as web's unmounted mic does.
- **Turning the extension off** ends a recording within about 2 s, unsent. The thread wakes the app's
  poll each second, and only the poll of a folder that is on says it saw the take. An app the system
  stops polling, such as iOS in the background, loses its recording the same way.
- **The page** picks the language with a segmented control and the model with radio rows, where web
  has two dropdowns: a details page has no layer for a menu. A save or read that fails is a toast.
- **Permission**: on macOS a take first asks for the microphone through AVFoundation (Rune's
  `Recorder::request_permission`), which also lists the app under Privacy & Security, Microphone. A
  refusal is a toast that says where to allow it. iOS asks when the first recording starts; a refusal there is a toast too.
- **The bundles** carry `NSMicrophoneUsageDescription` (`native/build.sh` for every Apple target).
  Without it the system ends the app at the first recording.
- **Unlike web**: the button has no ping ring. Actions time out at 15 s, so a model that loads slower
  than that fails the first dictation; the next one finds it loaded. A cold load took 0.6 s here.

The design follows Pi Pocket's `local-dictation`.
