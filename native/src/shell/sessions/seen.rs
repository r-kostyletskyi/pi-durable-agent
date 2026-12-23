//! Marking the open session as seen (web's `lib/seen.ts`): when it is unseen while someone is looking, tell the server
//! once, and again only if it becomes unseen again or the window is looked at again.

use rune::Tx;

use crate::stream::background;
use crate::{State, api};

/// What has been asked for, so a frame does not ask twice for the same look.
#[derive(Default)]
pub struct Seen {
    asked: Option<u64>,
}

impl Seen {
    /// The session to mark now, if any. Visible alone is not enough: a window left in sight on a computer nobody
    /// sits at would mark the phone's work, so `looking` is the window having the focus.
    pub fn step(&mut self, session: Option<u64>, unseen: bool, looking: bool) -> Option<u64> {
        let session = session.filter(|_| unseen && looking);
        if session.is_none() {
            self.asked = None;
        } else if self.asked != session {
            self.asked = session;
            return session;
        }
        None
    }
}

/// Called from `poll`: asks the server, and once it answers shows the row as seen without waiting for the stream.
pub fn check(s: &mut State) {
    let unseen = s
        .current
        .and_then(|id| s.rows.iter().find(|row| row.id == id))
        .is_some_and(|row| row.unseen);
    if let Some(id) = s.sessions.seen.step(s.current, unseen, s.shell.focused) {
        background(
            s,
            move |servers| api::mark_seen(&servers.current(), id),
            move |s, _: &mut Tx, answer| {
                if answer.is_err() {
                    return false;
                }
                s.rows
                    .edit()
                    .iter_mut()
                    .filter(|row| row.id == id && row.unseen)
                    .for_each(|row| row.unseen = false);
                true
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prefs::Prefs;
    use crate::{scenes, stub};

    #[test]
    fn it_marks_once_per_look_and_again_when_the_session_is_unseen_again_or_the_window_is_looked_at_again()
     {
        let mut seen = Seen::default();
        assert_eq!(seen.step(Some(1), true, true), Some(1));
        assert_eq!(seen.step(Some(1), true, true), None, "already asked");
        // The answer came and the row is seen; later it finishes another run while unseen.
        assert_eq!(seen.step(Some(1), false, true), None);
        assert_eq!(seen.step(Some(1), true, true), Some(1));
        // Nobody is looking: nothing is marked, and the next look marks it.
        assert_eq!(seen.step(Some(1), true, false), None);
        assert_eq!(seen.step(Some(1), true, true), Some(1));
        // Another session open is another ask; the home page asks nothing.
        assert_eq!(seen.step(Some(2), true, true), Some(2));
        assert_eq!(seen.step(None, true, true), None);
    }

    #[test]
    fn an_unseen_open_session_in_a_focused_window_is_marked_on_the_server_and_shown_seen() {
        let (url, requests) = stub::answering(200, "{}");
        let mut s = State::with(Prefs::memory());
        scenes::sample(&mut s);
        s.servers = crate::api::Servers::new(&url, None);
        s.current = Some(2);
        assert!(s.rows.iter().any(|row| row.id == 2 && row.unseen));

        s.shell.focused = false;
        check(&mut s);
        assert!(
            requests
                .recv_timeout(std::time::Duration::from_millis(300))
                .is_err(),
            "a window nobody looks at marks nothing"
        );

        s.shell.focused = true;
        check(&mut s);
        let request = stub::next(&requests);
        assert_eq!(request.line, "POST /api/sessions/seen HTTP/1.1");
        assert_eq!(request.json(), serde_json::json!({"session": 2}));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while s.rows.iter().any(|row| row.id == 2 && row.unseen)
            && std::time::Instant::now() < deadline
        {
            crate::stream::answers(&mut s, &mut Tx::default());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(!s.rows.iter().any(|row| row.id == 2 && row.unseen));
    }
}
