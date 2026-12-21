//! The microphone on macOS and iOS through an AudioQueue, shaped like Rune's voice unit so `record.rs` reads it the
//! same way.
//!
//! Rune's `Voice` does not do here: on macOS its voice-processing unit takes about 1.1 s to start, so the first words
//! were lost, and on iOS it rebuilds at every route change while building posts the next one
//! (`RouteConfigurationChange`, the same ports), so a take kept about one second in six. An AudioQueue starts at once,
//! does not follow route changes, and records the server's 16 kHz mono 16-bit PCM as it is. It has no echo
//! cancellation, so the start tone can reach the recording.

use std::ffi::c_void;
use std::ptr;
use std::sync::{Arc, Mutex, PoisonError};

use pi_durable_agent_native_sdk::rune::media::voice::VoiceState;
#[cfg(target_os = "ios")]
use rune_objc::av_foundation::{
    AVAudioSession, AVAudioSessionCategoryOptions, AVAudioSessionCategoryPlayAndRecord,
    AVAudioSessionModeDefault, AVAudioSessionSetActiveOptions,
};
#[cfg(target_os = "ios")]
use rune_objc::{NSString, msg_send};

/// A tenth of a second per buffer; three keep the queue fed while one is read.
const BUFFERS: usize = 3;
/// `AVAudioSessionRecordPermissionDenied`, the four characters `deny`.
#[cfg(target_os = "ios")]
const DENIED: usize = u32::from_be_bytes(*b"deny") as usize;

type Queue = *mut c_void;

#[repr(C)]
struct Format {
    sample_rate: f64,
    format_id: u32,
    format_flags: u32,
    bytes_per_packet: u32,
    frames_per_packet: u32,
    bytes_per_frame: u32,
    channels_per_frame: u32,
    bits_per_channel: u32,
    reserved: u32,
}

#[repr(C)]
struct Buffer {
    capacity: u32,
    data: *mut c_void,
    size: u32,
    user_data: *mut c_void,
    packet_capacity: u32,
    packets: *mut c_void,
    packet_count: u32,
}

type InputCallback =
    unsafe extern "C" fn(*mut c_void, Queue, *mut Buffer, *const c_void, u32, *const c_void);
type OutputCallback = unsafe extern "C" fn(*mut c_void, Queue, *mut Buffer);

#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioQueueNewInput(
        format: *const Format,
        callback: InputCallback,
        user_data: *mut c_void,
        run_loop: *const c_void,
        run_loop_mode: *const c_void,
        flags: u32,
        queue: *mut Queue,
    ) -> i32;
    fn AudioQueueNewOutput(
        format: *const Format,
        callback: OutputCallback,
        user_data: *mut c_void,
        run_loop: *const c_void,
        run_loop_mode: *const c_void,
        flags: u32,
        queue: *mut Queue,
    ) -> i32;
    fn AudioQueueAllocateBuffer(queue: Queue, bytes: u32, buffer: *mut *mut Buffer) -> i32;
    fn AudioQueueEnqueueBuffer(
        queue: Queue,
        buffer: *mut Buffer,
        packets: u32,
        descriptions: *const c_void,
    ) -> i32;
    fn AudioQueueStart(queue: Queue, at: *const c_void) -> i32;
    fn AudioQueueStop(queue: Queue, immediate: u8) -> i32;
    fn AudioQueueDispose(queue: Queue, immediate: u8) -> i32;
}

/// 16-bit signed, packed, mono linear PCM at `rate`.
fn format(rate: u32) -> Format {
    Format {
        sample_rate: f64::from(rate),
        format_id: u32::from_be_bytes(*b"lpcm"),
        // `kAudioFormatFlagIsSignedInteger | kAudioFormatFlagIsPacked`.
        format_flags: (1 << 2) | (1 << 3),
        bytes_per_packet: 2,
        frames_per_packet: 1,
        bytes_per_frame: 2,
        channels_per_frame: 1,
        bits_per_channel: 16,
        reserved: 0,
    }
}

fn check(status: i32, what: &str) -> Result<(), String> {
    if status == 0 {
        Ok(())
    } else {
        Err(format!("{what} failed (OSStatus {status})"))
    }
}

struct Shared {
    rate: u32,
    input: Queue,
    heard: Mutex<Vec<f32>>,
    tones: Mutex<Vec<Queue>>,
    failed: Mutex<Option<String>>,
}

// SAFETY: AudioQueue handles may be started, stopped and disposed from any thread; the rest is behind mutexes.
unsafe impl Send for Shared {}
// SAFETY: as `Send`.
unsafe impl Sync for Shared {}

/// Starts the recording and, dropped, ends it and lets the audio session go.
pub struct Voice(Arc<Shared>);
/// What the microphone heard, read in order.
pub struct Mic(Arc<Shared>);
/// Plays a tone beside the recording.
pub struct Speaker(Arc<Shared>);

/// Copies one filled buffer out and hands it back to the queue.
unsafe extern "C" fn heard(
    user_data: *mut c_void,
    queue: Queue,
    buffer: *mut Buffer,
    _: *const c_void,
    _: u32,
    _: *const c_void,
) {
    // SAFETY: `user_data` is the `Shared` that `Voice` keeps alive until the queue is disposed, and `buffer` is one
    // of that queue's buffers, holding `size` bytes of 16-bit samples.
    let (shared, buffer) = unsafe { (&*user_data.cast::<Shared>(), &*buffer) };
    // SAFETY: as above; `data` is 2-byte aligned and `size` is a whole number of samples.
    let samples =
        unsafe { std::slice::from_raw_parts(buffer.data.cast::<i16>(), buffer.size as usize / 2) };
    shared
        .heard
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .extend(samples.iter().map(|sample| f32::from(*sample) / 32768.0));
    // SAFETY: re-enqueues the buffer this queue handed over; after a stop the queue refuses it, which is fine.
    unsafe { AudioQueueEnqueueBuffer(queue, ptr::from_ref(buffer).cast_mut(), 0, ptr::null()) };
}

/// A tone's one buffer is spent: nothing to refill.
unsafe extern "C" fn played(_: *mut c_void, _: Queue, _: *mut Buffer) {}

/// Asks iOS for a session that records and plays on the speaker. A refusal of the microphone says so; the first
/// recording asks for it.
#[cfg(target_os = "ios")]
fn activate() -> Result<(), String> {
    let session = AVAudioSession::shared_instance();
    // SAFETY: `recordPermission` takes no arguments and answers an `NSUInteger`.
    let permission: usize = unsafe { msg_send![session.as_objc_ptr(), recordPermission] };
    if permission == DENIED {
        return Err(
            "Pi Durable may not use the microphone: allow it in Settings, Pi Durable, Microphone."
                .to_owned(),
        );
    }
    // SAFETY: AVFoundation's immutable `NSString *` constants.
    let (category, mode) = unsafe {
        (
            NSString::retain_ptr(AVAudioSessionCategoryPlayAndRecord),
            NSString::retain_ptr(AVAudioSessionModeDefault),
        )
    };
    let (Some(category), Some(mode)) = (category, mode) else {
        return Err("AVFoundation has no PlayAndRecord category".to_owned());
    };
    let refused = |error: Option<rune_objc::Retained<rune_objc::foundation::NSError>>| {
        error.map_or_else(
            || "unknown error".to_owned(),
            |error| error.localized_description().to_string(),
        )
    };
    session
        .set_category_mode_options(
            &category,
            &mode,
            AVAudioSessionCategoryOptions::DefaultToSpeaker
                | AVAudioSessionCategoryOptions::AllowBluetooth,
        )
        .map_err(|error| format!("AVAudioSession setCategory failed: {}", refused(error)))?;
    session
        .set_active(true)
        .map_err(|error| format!("AVAudioSession setActive failed: {}", refused(error)))
}

#[cfg(target_os = "macos")]
fn deactivate() {}

pub fn open(rate: u32) -> Result<(Voice, Mic, Speaker), String> {
    activate()?;
    let mut shared = Arc::new(Shared {
        rate,
        input: ptr::null_mut(),
        heard: Mutex::new(Vec::new()),
        tones: Mutex::new(Vec::new()),
        failed: Mutex::new(None),
    });
    let user_data = Arc::as_ptr(&shared).cast_mut().cast::<c_void>();
    let mut input: Queue = ptr::null_mut();
    // SAFETY: a valid format and callback; `user_data` outlives the queue, which `Voice`'s drop disposes first.
    let status = unsafe {
        AudioQueueNewInput(
            &format(rate),
            heard,
            user_data,
            ptr::null(),
            ptr::null(),
            0,
            &mut input,
        )
    };
    if let Err(error) = check(status, "AudioQueueNewInput") {
        deactivate();
        return Err(error);
    }
    // Only this function holds the `Arc` yet.
    if let Some(only) = Arc::get_mut(&mut shared) {
        only.input = input;
    }
    let voice = Voice(shared.clone());
    let bytes = rate / 10 * 2;
    for _ in 0..BUFFERS {
        let mut buffer = ptr::null_mut();
        // SAFETY: `input` is a live queue; the queue owns its buffers and frees them when disposed.
        check(
            unsafe { AudioQueueAllocateBuffer(input, bytes, &mut buffer) },
            "AudioQueueAllocateBuffer",
        )?;
        // SAFETY: an empty buffer of this queue.
        check(
            unsafe { AudioQueueEnqueueBuffer(input, buffer, 0, ptr::null()) },
            "AudioQueueEnqueueBuffer",
        )?;
    }
    Ok((voice, Mic(shared.clone()), Speaker(shared)))
}

/// macOS has no audio session: `record.rs` asks for the microphone first.
#[cfg(target_os = "macos")]
fn activate() -> Result<(), String> {
    Ok(())
}

#[cfg(target_os = "ios")]
fn deactivate() {
    let _ = AVAudioSession::shared_instance().set_active_with_options(
        false,
        AVAudioSessionSetActiveOptions::NotifyOthersOnDeactivation,
    );
}

impl Voice {
    pub fn start(&self) {
        // SAFETY: a live queue with its buffers enqueued.
        if let Err(error) = check(
            unsafe { AudioQueueStart(self.0.input, ptr::null()) },
            "AudioQueueStart",
        ) {
            *self.0.failed.lock().unwrap_or_else(PoisonError::into_inner) = Some(error);
        }
    }

    pub fn state(&self) -> VoiceState {
        match self
            .0
            .failed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
        {
            Some(error) => VoiceState::Failed(error),
            None => VoiceState::Running,
        }
    }
}

impl Drop for Voice {
    fn drop(&mut self) {
        let tones =
            std::mem::take(&mut *self.0.tones.lock().unwrap_or_else(PoisonError::into_inner));
        // SAFETY: each queue is live; an immediate stop and dispose returns once no callback can run, so the
        // `Shared` the input's callback reads is still alive.
        unsafe {
            AudioQueueStop(self.0.input, 1);
            AudioQueueDispose(self.0.input, 1);
            for tone in tones {
                AudioQueueDispose(tone, 1);
            }
        }
        deactivate();
    }
}

impl Mic {
    /// Up to `into.len()` samples, oldest first; the number copied.
    pub fn read(&mut self, into: &mut [f32]) -> usize {
        let mut heard = self.0.heard.lock().unwrap_or_else(PoisonError::into_inner);
        let count = into.len().min(heard.len());
        into[..count].copy_from_slice(&heard[..count]);
        heard.drain(..count);
        count
    }
}

impl Speaker {
    /// Plays `samples` at once, on a queue of its own that `Voice`'s drop disposes.
    pub fn push(&mut self, samples: &[f32]) -> Result<usize, String> {
        let mut queue: Queue = ptr::null_mut();
        // SAFETY: a valid format and a callback that reads nothing.
        let status = unsafe {
            AudioQueueNewOutput(
                &format(self.0.rate),
                played,
                ptr::null_mut(),
                ptr::null(),
                ptr::null(),
                0,
                &mut queue,
            )
        };
        check(status, "AudioQueueNewOutput")?;
        self.0
            .tones
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(queue);
        let bytes = crate::record::pcm(samples);
        let mut buffer: *mut Buffer = ptr::null_mut();
        // SAFETY: `queue` is live; the buffer holds `bytes.len()` bytes, filled before it is enqueued.
        unsafe {
            check(
                AudioQueueAllocateBuffer(queue, bytes.len() as u32, &mut buffer),
                "AudioQueueAllocateBuffer",
            )?;
            ptr::copy_nonoverlapping(bytes.as_ptr(), (*buffer).data.cast::<u8>(), bytes.len());
            (*buffer).size = bytes.len() as u32;
            check(
                AudioQueueEnqueueBuffer(queue, buffer, 0, ptr::null()),
                "AudioQueueEnqueueBuffer",
            )?;
            check(AudioQueueStart(queue, ptr::null()), "AudioQueueStart")?;
        }
        Ok(samples.len())
    }
}
