//! Web's `useBooleanAction`: an on/off per session kept by a half's server half, read with its `state` action
//! and written with `set`, both answering `{ on }`. Nothing is known until the server has answered. A reading is
//! made when the session opens, and again by `read` (a popover opening: web's other tab runs the same switch); a
//! session that has never answered gets a few tries. `toggle` saves, then settles on what the server holds.

use rune::{Latest, Tx, Waker};
use serde_json::{Value, json};

use crate::{Actions, Host, Store};

const RETRY_S: f64 = 5.0;
/// Tries per session: an unreachable server does not need a poll that never ends.
const ATTEMPTS: u32 = 3;

pub struct SessionSwitch {
    extension: &'static str,
    /// The session `on` is for.
    session: Option<u64>,
    on: Option<bool>,
    /// The newest reading or save, latest-wins: an older answer is dropped, so a save outranks the readings
    /// before it.
    answers: Latest<(u64, Result<bool, String>)>,
    /// The newest request is a save: a reading asked for meanwhile would see the value from before it.
    saving: bool,
    tries: u32,
    retry_at: Option<f64>,
}

impl SessionSwitch {
    pub fn new(extension: &'static str) -> Self {
        Self {
            extension,
            session: None,
            on: None,
            answers: Latest::default(),
            saving: false,
            tries: 0,
            retry_at: None,
        }
    }

    /// Whether it is on in the open session; `None` until the server has said.
    pub fn on(&self) -> Option<bool> {
        self.on
    }

    fn request(&mut self, save: Option<bool>, actions: Actions, waker: Option<Waker>) {
        let Some(id) = self.session else {
            return;
        };
        if save.is_none() && self.saving && self.answers.is_busy() {
            return;
        }
        if let Some(waker) = waker {
            self.answers.set_waker(waker);
        }
        self.saving = save.is_some();
        let extension = self.extension;
        self.answers.request(actions, move |actions| {
            let state = |actions: &Actions| {
                let answer = actions.call(extension, "state", Some(id), &Value::Null)?;
                answer
                    .get("on")
                    .and_then(Value::as_bool)
                    .ok_or_else(|| format!("Invalid {extension} state"))
            };
            if let Some(on) = save {
                // Settle on what the server stored, after a success and after a failure alike.
                let _ = actions.call(extension, "set", Some(id), &json!({ "on": on }));
            }
            (id, state(&actions))
        });
    }
}

/// Reads the switch again, as a popover opening does.
pub fn read<S: Host>(s: &mut S, at: fn(&mut Store) -> &mut SessionSwitch) {
    let (actions, waker) = (s.actions(), s.waker());
    at(s.store_mut()).request(None, actions, waker);
}

/// Saves `on` for the open session.
pub fn toggle<S: Host>(s: &mut S, on: bool, at: fn(&mut Store) -> &mut SessionSwitch) {
    let (actions, waker) = (s.actions(), s.waker());
    at(s.store_mut()).request(Some(on), actions, waker);
}

/// Follows the open session and takes the answers; true when what the switch shows changed.
pub fn poll<S: Host>(s: &mut S, tx: &mut Tx, at: fn(&mut Store) -> &mut SessionSwitch) -> bool {
    let session = s.session();
    let now = tx.clock();
    let held = at(s.store_mut());
    let moved = held.session != session;
    if moved || held.retry_at.is_some_and(|due| now >= due) {
        let (actions, waker) = (s.actions(), s.waker());
        let held = at(s.store_mut());
        if moved {
            held.session = session;
            held.on = None;
            held.tries = 0;
        }
        held.retry_at = None;
        held.request(None, actions, waker);
    }
    let held = at(s.store_mut());
    let mut changed = moved;
    if let Some((id, answer)) = held.answers.take()
        && held.session == Some(id)
    {
        held.saving = false;
        match answer {
            Ok(on) => {
                changed |= held.on != Some(on);
                held.on = Some(on);
                held.tries = 0;
            }
            Err(_) => {
                held.tries += 1;
                if held.tries < ATTEMPTS {
                    held.retry_at = Some(now + RETRY_S);
                }
            }
        }
    }
    if let Some(due) = held.retry_at {
        tx.wake_at(due);
    }
    changed
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::theme::{Flavour, Theme};

    /// What the fake server holds: the switch, and whether it answers at all.
    static SERVER: Mutex<(bool, bool)> = Mutex::new((false, true));

    fn call(_: &str, _: &str, name: &str, _: Option<u64>, args: &Value) -> Result<Value, String> {
        let mut held = SERVER.lock().map_err(|_| "poisoned".to_owned())?;
        if !held.1 {
            return Err("the server did not answer".to_owned());
        }
        if name == "set" {
            held.0 = args["on"].as_bool().unwrap_or(held.0);
        }
        Ok(json!({ "on": held.0 }))
    }

    struct App {
        theme: Theme,
        session: Option<u64>,
        store: Store,
    }

    impl Host for App {
        fn theme(&self) -> &Theme {
            &self.theme
        }
        fn session(&self) -> Option<u64> {
            self.session
        }
        fn busy(&self) -> bool {
            false
        }
        fn cwd(&self) -> Option<&str> {
            None
        }
        fn model(&self) -> Option<&str> {
            None
        }
        fn revision(&self) -> u64 {
            0
        }
        fn toast(&mut self, _: &mut Tx, _: crate::Tone, _: String) {}
        fn open_session(&mut self, _: u64) {}
        fn now(&self) -> f64 {
            0.0
        }
        fn pref(&self, _: &str) -> Option<String> {
            None
        }
        fn set_pref(&self, _: &str, _: String) {}
        fn sessions(&self) -> Vec<crate::SessionRow<'_>> {
            Vec::new()
        }
        fn alert_session(&mut self, _: &mut Tx, _: u64, _: String, _: String) {}
        fn append_draft(&mut self, _: u64, _: &str) {}
        fn draft(&self) -> Option<(&str, std::ops::Range<usize>)> {
            None
        }
        fn set_draft(&mut self, _: String, _: usize) {}
        fn picker(&self) -> Option<String> {
            None
        }
        fn settings_open(&self) -> bool {
            false
        }
        fn window_focused(&self) -> bool {
            true
        }
        fn details_open(&self) -> Option<&str> {
            None
        }
        fn store(&self) -> &Store {
            &self.store
        }
        fn store_mut(&mut self) -> &mut Store {
            &mut self.store
        }
        fn actions(&self) -> Actions {
            Actions {
                server: String::new(),
                call,
            }
        }
        fn waker(&self) -> Option<Waker> {
            None
        }

        fn run_command(&mut self, _: &mut Tx, _: &str) -> bool {
            false
        }
    }

    struct Held(SessionSwitch);

    impl Default for Held {
        fn default() -> Self {
            Self(SessionSwitch::new("test"))
        }
    }

    fn at(store: &mut Store) -> &mut SessionSwitch {
        &mut store.get_mut::<Held>().0
    }

    /// Polls until the answer in flight has landed.
    fn settle(app: &mut App, clock: f64) {
        let start = Instant::now();
        loop {
            poll(app, &mut Tx::at(clock), at);
            if !at(&mut app.store).answers.is_busy() || start.elapsed() > Duration::from_secs(5) {
                poll(app, &mut Tx::at(clock), at);
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    // One test: the fake server is one static.
    #[test]
    fn it_reads_saves_follows_the_session_and_gives_up_after_three_tries() {
        let mut app = App {
            theme: Theme::new(Flavour::Mocha),
            session: Some(1),
            store: Store::default(),
        };
        *SERVER.lock().unwrap() = (true, true);
        settle(&mut app, 0.0);
        assert_eq!(at(&mut app.store).on(), Some(true));

        toggle(&mut app, false, at);
        settle(&mut app, 0.0);
        assert_eq!(at(&mut app.store).on(), Some(false));
        assert!(!SERVER.lock().unwrap().0);

        // Another session knows nothing until the server says, and a server that does not answer is asked
        // three times in all, five seconds apart.
        SERVER.lock().unwrap().1 = false;
        app.session = Some(2);
        poll(&mut app, &mut Tx::at(0.0), at);
        assert_eq!(at(&mut app.store).on(), None);
        settle(&mut app, 0.0);
        assert_eq!(at(&mut app.store).tries, 1);
        settle(&mut app, 5.0);
        settle(&mut app, 10.0);
        assert_eq!(at(&mut app.store).tries, 3);
        assert_eq!(at(&mut app.store).retry_at, None);
        SERVER.lock().unwrap().1 = true;
        settle(&mut app, 20.0);
        assert_eq!(at(&mut app.store).on(), None);
    }
}
