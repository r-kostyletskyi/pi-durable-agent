//! The microphone where Rune has no voice unit (Windows, Linux, Android): its plain input stream and a PCM output,
//! shaped like `queue.rs` so `record.rs` reads them the same way.
//!
//! Rune's `Voice` fails on these with "echo-cancelled two-way voice audio isn't supported on this platform yet".
//! The input stream opens WASAPI (or PulseAudio, ALSA) at 16 kHz mono, which the OS resamples to. It has no echo
//! cancellation, so the start tone can reach the recording.

use std::time::Duration;

use pi_durable_agent_native_sdk::rune::media::voice::VoiceState;
use pi_durable_agent_native_sdk::rune::media::{
    AudioInputConfig, AudioInputState, AudioInputStream, AudioOutput, AudioOutputSpec, SampleFormat,
};

/// Starts the tones and, dropped, closes the microphone.
pub struct Voice {
    input: AudioInputStream,
    output: Option<AudioOutput>,
}
/// What the microphone heard, read in order.
pub struct Mic(AudioInputStream);
/// Plays a tone beside the recording.
pub struct Speaker(Option<AudioOutput>);

/// The microphone records from here on; `Voice::start` only plays what `Speaker` queued.
pub fn open(rate: u32, buffer: Duration) -> Result<(Voice, Mic, Speaker), String> {
    let input = AudioInputStream::open(AudioInputConfig::new(rate, 1).buffer_duration(buffer))
        .map_err(|error| error.to_string())?;
    // No speaker loses the tones, not the recording.
    let output = AudioOutput::open(AudioOutputSpec::new(SampleFormat::F32, rate, 1)).ok();
    Ok((
        Voice {
            input: input.clone(),
            output: output.clone(),
        },
        Mic(input),
        Speaker(output),
    ))
}

impl Voice {
    pub fn start(&self) {
        if let Some(output) = &self.output {
            output.play();
        }
    }

    pub fn state(&self) -> VoiceState {
        match self.input.state() {
            AudioInputState::DeviceLost(why) => VoiceState::Failed(why),
            _ => VoiceState::Running,
        }
    }
}

impl Mic {
    /// Up to `into.len()` samples, oldest first; the number copied.
    pub fn read(&mut self, into: &mut [f32]) -> usize {
        self.0.try_read_samples(into)
    }
}

impl Speaker {
    pub fn push(&mut self, samples: &[f32]) -> Result<usize, String> {
        let output = self.0.as_ref().ok_or("no audio output")?;
        output.push_f32(samples).map_err(|error| error.to_string())
    }
}
