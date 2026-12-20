//! Writes to the server that must go in the order they were made, and not be lost: a thread of its own takes what is
//! sent, writes only the newest of what has piled up, and says so when a write fails. The folder layout and the
//! favourites are written this way, as web's `PUT`s are not (two in flight may land out of order).
//!
//! A quit waits for the thread, for a short while (`close`), so the last edit is not lost to the window closing.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use rune::{Tx, Waker};

use crate::State;
use crate::api::Servers;
use crate::composer::notice::{self, Tone};
use crate::stream::{Frame, Then};

/// What the thread needs of the state, taken before it starts.
pub struct Context {
    servers: Servers,
    outbox: Sender<Frame>,
    waker: Option<Waker>,
}

impl Context {
    pub fn of(s: &State) -> Self {
        Self {
            servers: s.servers.clone(),
            outbox: s.outbox.clone(),
            waker: s.waker.clone(),
        }
    }
}

pub struct Saver<T> {
    send: Option<Sender<T>>,
    done: Option<Receiver<()>>,
    /// Values sent and not yet written (or given up on): a read of what is being written would be stale.
    pending: Arc<AtomicUsize>,
    write: fn(&str, &T) -> Result<(), String>,
    /// What the toast says when a write fails.
    failure: &'static str,
}

impl<T: Send + 'static> Saver<T> {
    pub fn new(write: fn(&str, &T) -> Result<(), String>, failure: &'static str) -> Self {
        Self {
            send: None,
            done: None,
            pending: Arc::new(AtomicUsize::new(0)),
            write,
            failure,
        }
    }

    /// Whether something sent has not been written yet.
    pub fn pending(&self) -> bool {
        self.pending.load(Ordering::SeqCst) > 0
    }

    pub fn send(&mut self, context: Context, value: T) {
        if self.send.is_none() {
            let (send, receive) = channel::<T>();
            let (finished, done) = channel();
            let (write, failure, pending) = (self.write, self.failure, Arc::clone(&self.pending));
            std::thread::spawn(move || {
                run(&context, &receive, write, failure, &pending);
                let _ = finished.send(());
            });
            self.send = Some(send);
            self.done = Some(done);
        }
        if let Some(send) = &self.send {
            self.pending.fetch_add(1, Ordering::SeqCst);
            if send.send(value).is_err() {
                self.pending.fetch_sub(1, Ordering::SeqCst);
            }
        }
    }

    /// Stops taking writes and waits up to `wait` for the one in flight and what is queued; a quit calls this once.
    pub fn close(&mut self, wait: Duration) {
        self.send = None;
        if let Some(done) = self.done.take() {
            let _ = done.recv_timeout(wait);
        }
    }
}

fn run<T>(
    context: &Context,
    receive: &Receiver<T>,
    write: fn(&str, &T) -> Result<(), String>,
    failure: &'static str,
    pending: &AtomicUsize,
) {
    // `recv` hands over what is queued even after the sender is gone, so a close still writes it.
    while let Ok(mut value) = receive.recv() {
        let mut taken = 1;
        // Several edits in a row are one write of the last.
        while let Ok(newer) = receive.try_recv() {
            value = newer;
            taken += 1;
        }
        if write(&context.servers.current(), &value).is_err() {
            let said: Then = Box::new(move |s: &mut State, tx: &mut Tx| {
                notice::say(s, tx, Tone::Error, failure);
                true
            });
            if context.outbox.send(Frame::Then(said)).is_ok()
                && let Some(wake) = &context.waker
            {
                wake();
            }
        }
        pending.fetch_sub(taken, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Instant;

    use super::*;
    use crate::prefs::Prefs;

    static WRITTEN: Mutex<Vec<u32>> = Mutex::new(Vec::new());

    fn slow(_: &str, value: &u32) -> Result<(), String> {
        std::thread::sleep(Duration::from_millis(150));
        WRITTEN.lock().unwrap().push(*value);
        Ok(())
    }

    fn refused(_: &str, _: &u32) -> Result<(), String> {
        Err("no".into())
    }

    #[test]
    fn a_pile_of_values_is_written_in_order_ending_in_the_last_and_a_close_waits_for_them() {
        let s = State::with(Prefs::memory());
        let mut saver = Saver::new(slow, "failed");
        for value in 1..=4 {
            saver.send(Context::of(&s), value);
        }
        assert!(saver.pending());
        saver.close(Duration::from_secs(10));
        assert!(
            !saver.pending(),
            "close returns once everything sent is written"
        );
        let written = WRITTEN.lock().unwrap().clone();
        assert_eq!(
            written.last(),
            Some(&4),
            "the last value is always the one written last"
        );
        assert!(
            written.windows(2).all(|pair| pair[0] < pair[1]),
            "in the order made: {written:?}"
        );
    }

    #[test]
    fn a_close_gives_up_after_its_limit_and_a_failed_write_says_so_and_is_no_longer_pending() {
        let mut s = State::with(Prefs::memory());
        let mut saver = Saver::new(refused, "Could not save it.");
        saver.send(Context::of(&s), 1);
        let deadline = Instant::now() + Duration::from_secs(10);
        while s.notice.is_none() && Instant::now() < deadline {
            crate::stream::answers(&mut s, &mut Tx::default());
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            s.notice.as_ref().map(|notice| notice.said()),
            Some((Tone::Error, "Could not save it."))
        );
        assert!(!saver.pending());

        let mut waiting = Saver::new(slow, "failed");
        waiting.send(Context::of(&s), 9);
        let started = Instant::now();
        waiting.close(Duration::from_millis(20));
        assert!(
            started.elapsed() < Duration::from_millis(140),
            "it does not wait past its limit"
        );
        std::thread::sleep(Duration::from_millis(300));
    }
}
