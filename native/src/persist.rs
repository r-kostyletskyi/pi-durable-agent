//! Writes to the prefs files, off the UI thread. Rune's `Prefs::set` reloads, parses and `fsync`s the whole
//! file under a lock: 5 ms on a warm disk and 16 ms on a cold one, which is a dropped frame when it runs in
//! `poll` or a handler. A `Writer` owns the store on a thread of its own and `set` only queues.
//!
//! Writes to one key are applied in the order they were made, and a burst of them to the same key is
//! written once, as its last value ("the latest wins"): a key's file never holds anything but what was
//! last set. `flush` waits for what is queued, for the app's quit.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use rune::prefs::{Prefs, ToPrefsValue};

type Job = Box<dyn FnOnce(&mut Prefs) + Send>;

enum Message {
    Set(String, Job),
    Flush(Sender<()>),
}

pub struct Writer {
    queue: Sender<Message>,
}

/// How long a quit waits for the disk before it goes without.
const FLUSH_WAIT: Duration = Duration::from_secs(2);

impl Writer {
    /// Takes `store`, which the thread writes to from now on.
    pub fn new(store: Prefs) -> Self {
        let (queue, inbox) = channel();
        std::thread::spawn(move || run(store, &inbox));
        Self { queue }
    }

    /// Queues `value` for `key`; returns at once.
    pub fn set<T: ToPrefsValue + Send + 'static>(&self, key: &str, value: T) {
        let name = key.to_owned();
        let job: Job = Box::new(move |store| {
            // A failed save is dropped: a preference is not worth stopping the app for.
            let _ = store.set(&name, &value);
        });
        let _ = self.queue.send(Message::Set(key.to_owned(), job));
    }

    /// Waits until everything queued so far is on disk.
    pub fn flush(&self) {
        let (done, wait) = channel();
        if self.queue.send(Message::Flush(done)).is_ok() {
            let _ = wait.recv_timeout(FLUSH_WAIT);
        }
    }
}

fn run(mut store: Prefs, inbox: &Receiver<Message>) {
    // `recv` hands over what is queued even after the `Writer` is gone, so a dropped one still writes.
    while let Ok(first) = inbox.recv() {
        let mut sets: Vec<(String, Job)> = Vec::new();
        let mut flushes = Vec::new();
        for message in std::iter::once(first).chain(inbox.try_iter()) {
            match message {
                Message::Set(key, job) => match sets.iter_mut().find(|(held, _)| *held == key) {
                    Some(slot) => slot.1 = job,
                    None => sets.push((key, job)),
                },
                Message::Flush(done) => flushes.push(done),
            }
        }
        for (_, job) in sets {
            job(&mut store);
        }
        for done in flushes {
            let _ = done.send(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("pi-durable-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_queued_write_reaches_the_file_and_the_last_value_of_a_burst_is_the_one_kept() {
        let dir = dir("writer");
        let file = dir.join("prefs.json");
        let writer = Writer::new(Prefs::at(&file));
        for n in 0..200u64 {
            writer.set("last_session", n);
        }
        writer.set("other", "kept".to_owned());
        writer.flush();

        let read = Prefs::at(&file);
        assert_eq!(read.get::<u64>("last_session"), Some(199));
        assert_eq!(read.get::<String>("other"), Some("kept".to_owned()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_dropped_writer_still_writes_what_it_was_given() {
        let dir = dir("dropped");
        let file = dir.join("prefs.json");
        let writer = Writer::new(Prefs::at(&file));
        writer.set("last_session", 5u64);
        drop(writer);

        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while Prefs::at(&file).get::<u64>("last_session").is_none()
            && std::time::Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(Prefs::at(&file).get::<u64>("last_session"), Some(5));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
