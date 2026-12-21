//! Web's `web/record.ts` and `web/beep.ts` off the UI thread: one take records the microphone at what whisper
//! takes, says its start and end with a tone, and hands the audio to the server half, which transcribes it here.

use std::f32::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use pi_durable_agent_native_sdk::Actions;
use pi_durable_agent_native_sdk::rune::Waker;
use pi_durable_agent_native_sdk::rune::media::voice::VoiceState;
#[cfg(not(target_os = "ios"))]
use pi_durable_agent_native_sdk::rune::media::voice::{Voice, VoiceSpec};
use pi_durable_agent_native_sdk::serde_json::{Value, json};

use crate::FOLDER;

/// What the model takes: 16 kHz mono. Rune's voice unit resamples the microphone to it.
const RATE: u32 = 16_000;
/// Web's `PART_BYTES` of 16-bit samples: base64 keeps a part well under what the server reads at once.
const PART_SAMPLES: usize = 150_000;
/// Shorter than this is a tap, not a word.
const MIN_SECONDS: f32 = 0.35;
/// The server drops a recording past 32 MiB of PCM (`server/parts.ts`'s `MAX_BYTES`), so a take stops there.
const MAX_SAMPLES: usize = 32 * 1024 * 1024 / 2;
/// How long the microphone's ring is left to fill between reads; it holds two seconds.
const READ_EVERY: Duration = Duration::from_millis(20);
/// Web's tone: 80 ms at one pitch, then the other, faded out by 160 ms.
const TONE_SECONDS: f32 = 0.17;
/// How often a take wakes the app's poll, which runs only while the extension is on and says it saw the take.
const BEAT: Duration = Duration::from_secs(1);
/// Beats without a poll after which the extension is off and the take ends, as web's unmounted mic drops it.
const MISSED_BEATS: u32 = 2;

/// One recording: running until `stop`, then sent and transcribed. Dropped, it stops and sends nothing.
pub struct Take {
    stop: Arc<AtomicBool>,
    seen: Arc<AtomicBool>,
    dropped: Arc<AtomicBool>,
    done: Receiver<Result<String, String>>,
}

impl Take {
    pub fn start(actions: Actions, waker: Option<Waker>) -> Take {
        let stop = Arc::new(AtomicBool::new(false));
        let seen = Arc::new(AtomicBool::new(true));
        let dropped = Arc::new(AtomicBool::new(false));
        let (send, done) = mpsc::channel();
        let (held, beat, gone) = (stop.clone(), seen.clone(), dropped.clone());
        thread::spawn(move || {
            let beat = waker.as_ref().map(|waker| (waker, &*beat));
            let result = take(&held, beat).and_then(|heard| {
                if gone.load(Ordering::Acquire) {
                    return Err("The recording was dropped.".to_owned());
                }
                transcribe(&actions, &heard)
            });
            held.store(true, Ordering::Release);
            let _ = send.send(result);
            if let Some(waker) = waker {
                waker();
            }
        });
        Take {
            stop,
            seen,
            dropped,
            done,
        }
    }

    /// Called from the half's poll: the extension is still on.
    pub fn seen(&self) {
        self.seen.store(true, Ordering::Release);
    }

    /// Still listening: not stopped by a press, by the server's cap, or by a failure.
    pub fn listening(&self) -> bool {
        !self.stop.load(Ordering::Acquire)
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
    }

    /// The words, or why there are none, once the take is over.
    pub fn result(&self) -> Option<Result<String, String>> {
        self.done.try_recv().ok()
    }
}

impl Drop for Take {
    fn drop(&mut self) {
        self.dropped.store(true, Ordering::Release);
        self.stop();
    }
}

/// What the microphone heard until `stop`, at `RATE`.
fn take(stop: &AtomicBool, beat: Option<(&Waker, &AtomicBool)>) -> Result<Vec<f32>, String> {
    allowed()?;
    // Echo cancellation on, as web asks `getUserMedia` for it: the tones and the room's hum reach the model as
    // words otherwise.
    #[cfg(not(target_os = "ios"))]
    let (voice, mut mic, mut speaker) = Voice::open(
        VoiceSpec::new(RATE, 1)
            .echo_cancellation(true)
            .mic_buffer(Duration::from_secs(2)),
    )
    .map_err(|error| format!("No microphone: {error}"))?;
    // Rune's voice unit on iOS rebuilds itself in a loop and loses most of the take: `ios.rs` says why.
    #[cfg(target_os = "ios")]
    let (voice, mut mic, mut speaker) =
        crate::ios::open(RATE).map_err(|error| format!("No microphone: {error}"))?;
    // Queued before the start, so the tone plays as the microphone opens.
    let _ = speaker.push(&tone(true));
    voice.start();
    let mut heard = Vec::new();
    let mut chunk = vec![0.0; RATE as usize / 10];
    let (mut beaten, mut missed) = (Instant::now(), 0);
    loop {
        if let VoiceState::Failed(why) = voice.state() {
            return Err(format!("No microphone: {why}"));
        }
        if let Some((waker, seen)) = beat
            && beaten.elapsed() >= BEAT
        {
            missed = if seen.swap(false, Ordering::AcqRel) {
                0
            } else {
                missed + 1
            };
            if missed >= MISSED_BEATS {
                return Err("Dictation was turned off while it recorded.".to_owned());
            }
            waker();
            beaten = Instant::now();
        }
        let read = mic.read(&mut chunk);
        heard.extend_from_slice(&chunk[..read]);
        if read == 0 {
            if !stop.load(Ordering::Acquire) && heard.len() < MAX_SAMPLES {
                thread::sleep(READ_EVERY);
                continue;
            }
            break;
        }
    }
    stop.store(true, Ordering::Release);
    let _ = speaker.push(&tone(false));
    // The unit goes with `voice`: it waits for the tone to play out.
    thread::sleep(Duration::from_secs_f32(TONE_SECONDS + 0.05));
    drop(voice);
    heard.truncate(MAX_SAMPLES);
    Ok(heard)
}

/// Asks macOS for the microphone the first time, which also lists the app under Privacy & Security. The voice unit
/// alone never asks: it is handed silence. iOS asks when `ios.rs` starts its first recording.
#[cfg(target_os = "macos")]
fn allowed() -> Result<(), String> {
    use pi_durable_agent_native_sdk::rune::{MicPermission, Recorder};
    let (send, answer) = mpsc::channel();
    Recorder::request_permission(move |permission| {
        let _ = send.send(permission);
    });
    match answer.recv() {
        Ok(MicPermission::Granted) => Ok(()),
        _ => Err(
            "Pi Durable may not use the microphone: allow it in System Settings, Privacy & Security, Microphone."
                .to_owned(),
        ),
    }
}

#[cfg(not(target_os = "macos"))]
fn allowed() -> Result<(), String> {
    Ok(())
}

/// Sends the recording in parts, then has the server transcribe it whole: split audio loses words at the cuts.
fn transcribe(actions: &Actions, heard: &[f32]) -> Result<String, String> {
    if (heard.len() as f32) < RATE as f32 * MIN_SECONDS {
        return Err("Too short to transcribe.".to_owned());
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let id = format!("native-{nanos}");
    for (seq, part) in heard.chunks(PART_SAMPLES).enumerate() {
        let args = json!({ "id": id, "seq": seq, "pcm": base64(&pcm(part)) });
        actions.call(FOLDER, "audio", None, &args)?;
    }
    let answer = actions.call(FOLDER, "transcribe", None, &json!({ "id": id }))?;
    let text = answer
        .get("text")
        .and_then(Value::as_str)
        .ok_or_else(|| "The dictation server answered without text.".to_owned())?;
    if text.is_empty() {
        return Err("Nothing was recognised.".to_owned());
    }
    Ok(text.to_owned())
}

/// Little-endian 16-bit PCM, clipped and cut toward zero as web's `Int16Array` stores it.
pub(crate) fn pcm(samples: &[f32]) -> Vec<u8> {
    samples
        .iter()
        .flat_map(|sample| ((sample.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())
        .collect()
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for group in bytes.chunks(3) {
        let n = group
            .iter()
            .enumerate()
            .fold(0u32, |n, (at, byte)| n | u32::from(*byte) << (16 - 8 * at));
        for at in 0..4 {
            out.push(if at <= group.len() {
                char::from(ALPHABET[(n >> (18 - 6 * at)) as usize & 63])
            } else {
                '='
            });
        }
    }
    out
}

/// Web's `beep`: rising when dictation starts, falling when it ends.
fn tone(rising: bool) -> Vec<f32> {
    let (from, to) = if rising {
        (660.0, 880.0)
    } else {
        (880.0, 660.0)
    };
    let rate = RATE as f32;
    let mut phase = 0.0f32;
    (0..(TONE_SECONDS * rate) as usize)
        .map(|at| {
            let t = at as f32 / rate;
            phase += TAU * if t < 0.08 { from } else { to } / rate;
            // Web's exponential ramps: from 0.0001 to 0.08 in 10 ms, back to 0.0001 by 160 ms.
            let gain = if t < 0.01 {
                0.0001 * 800f32.powf(t / 0.01)
            } else if t < 0.16 {
                0.08 * (0.0001f32 / 0.08).powf((t - 0.01) / 0.15)
            } else {
                0.0
            };
            phase.sin() * gain
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_is_the_standard_alphabet_with_padding() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(&[0xfb, 0xff, 0xbf]), "+/+/");
    }

    #[test]
    fn pcm_is_little_endian_and_clipped() {
        assert_eq!(
            pcm(&[0.0, 1.0, -1.0, 2.0]),
            [0, 0, 0xff, 0x7f, 0x01, 0x80, 0xff, 0x7f]
        );
    }

    #[test]
    fn a_tap_is_not_sent() {
        let actions = Actions {
            server: String::new(),
            call: |_, _, _, _, _| Err("sent".to_owned()),
        };
        let short = vec![0.0; (RATE as f32 * MIN_SECONDS) as usize - 1];
        assert_eq!(
            transcribe(&actions, &short),
            Err("Too short to transcribe.".to_owned())
        );
    }
}
