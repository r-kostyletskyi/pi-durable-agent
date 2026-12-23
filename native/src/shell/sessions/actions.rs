//! What a row's menu does to a session (web's `use-session-actions.ts`): rename, archive with an undo, delete after
//! asking. Each is a request on a thread of its own; while one is on its way the others wait (`pending`), as web's do.

use rune::{TextEdit, Tx};

use super::Rename;
use crate::composer::notice::{self, Tone};
use crate::protocol;
use crate::stream::{background, leave};
use crate::{State, api};

/// Web's `maxLength` on the name.
pub const MAX_NAME: usize = 80;
/// How long the archive's toast, with its Undo, stays.
const UNDO_FOR: f64 = 4.0;

/// Opens the rename form on `id`, filled with the name set by hand.
pub fn start_rename(s: &mut State, id: u64) {
    let name = s
        .rows
        .iter()
        .find(|row| row.id == id)
        .and_then(|row| row.name.clone())
        .unwrap_or_default();
    let mut draft = TextEdit::new(&name);
    draft.set_selection(0, draft.text.len());
    s.sessions.renaming = Some(Rename { id, draft });
}

/// Saves the name; an empty one returns the session to its automatic title. The list is read again after, as web does,
/// since the stream may not carry a title.
pub fn save_name(s: &mut State) {
    let Some(rename) = &s.sessions.renaming else {
        return;
    };
    if s.sessions.pending {
        return;
    }
    let id = rename.id;
    let name: String = rename.draft.text.chars().take(MAX_NAME).collect();
    s.sessions.pending = true;
    background(
        s,
        move |servers| {
            let server = servers.current();
            api::set_title(&server, id, &name)?;
            api::sessions(&server)
        },
        move |s, tx, answer| {
            s.sessions.pending = false;
            match answer {
                Ok(sessions) => {
                    let rows = s.rows.edit();
                    *rows = protocol::with_sessions_event(
                        std::mem::take(rows),
                        protocol::SessionsEvent::Sessions { sessions },
                    );
                    s.sessions.renaming = None;
                    tx.focus(format!("row/{id}/menu"), true);
                    notice::say(s, tx, Tone::Success, "Session renamed");
                }
                Err(_) => notice::say(
                    s,
                    tx,
                    Tone::Error,
                    "Could not rename the session. Please try again.",
                ),
            }
            true
        },
    );
}

/// Archives or restores; its toast has an Undo, which does the opposite.
pub fn set_archived(s: &mut State, id: u64, archived: bool) {
    if s.sessions.pending {
        return;
    }
    s.sessions.pending = true;
    background(
        s,
        move |servers| api::set_archived(&servers.current(), id, archived),
        move |s, tx, answer| {
            s.sessions.pending = false;
            match answer {
                Ok(()) => {
                    mark(s, id, archived);
                    notice::say_with_action(
                        s,
                        tx,
                        Tone::Success,
                        if archived {
                            "Session archived"
                        } else {
                            "Session restored"
                        },
                        UNDO_FOR,
                        "Undo",
                        move |s, tx| undo(s, tx, id, archived),
                    );
                }
                Err(_) => notice::say(
                    s,
                    tx,
                    Tone::Error,
                    "Could not update the archive. Please try again.",
                ),
            }
            true
        },
    );
}

/// Does the opposite of what `archived` says was done. The toast says so while it is on its way, as web's does.
fn undo(s: &mut State, tx: &mut Tx, id: u64, archived: bool) {
    notice::say(s, tx, Tone::Info, "Undoing…");
    background(
        s,
        move |servers| api::set_archived(&servers.current(), id, !archived),
        move |s, tx, answer| {
            match answer {
                Ok(()) => {
                    mark(s, id, !archived);
                    notice::say(
                        s,
                        tx,
                        Tone::Success,
                        if archived {
                            "Session restored"
                        } else {
                            "Session archived"
                        },
                    );
                }
                Err(_) => notice::say(s, tx, Tone::Error, "Could not undo. Please try again."),
            }
            true
        },
    );
}

/// The row as the server now has it, ahead of the stream.
fn mark(s: &mut State, id: u64, archived: bool) {
    s.rows
        .edit()
        .iter_mut()
        .filter(|row| row.id == id)
        .for_each(|row| row.archived = archived);
}

/// Asks before deleting: the menu's Delete only opens the question.
pub fn ask_delete(s: &mut State, id: u64) {
    let title = s
        .rows
        .iter()
        .find(|row| row.id == id)
        .and_then(|row| row.title.clone())
        .unwrap_or_else(|| "New session".to_owned());
    s.sessions.deleting = Some(super::Deleting { id, title });
}

/// Deletes for good (`pending` holds the question open meanwhile); the open session's page goes to Home.
pub fn confirm_delete(s: &mut State) {
    let Some(deleting) = &s.sessions.deleting else {
        return;
    };
    if s.sessions.pending {
        return;
    }
    let id = deleting.id;
    s.sessions.pending = true;
    background(
        s,
        move |servers| api::delete_session(&servers.current(), id),
        move |s, tx, answer| {
            s.sessions.pending = false;
            match answer {
                Ok(()) => {
                    s.rows.edit().retain(|row| row.id != id);
                    s.sessions.deleting = None;
                    if s.current == Some(id) {
                        leave(s);
                    }
                    notice::say(s, tx, Tone::Success, "Session deleted");
                }
                Err(_) => notice::say(
                    s,
                    tx,
                    Tone::Error,
                    "Could not delete the session. Please try again.",
                ),
            }
            true
        },
    );
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use rune::Tx;

    use super::*;
    use crate::prefs::Prefs;
    use crate::{scenes, stub};

    fn state(url: &str) -> State {
        let mut s = State::with(Prefs::memory());
        scenes::sample(&mut s);
        s.servers = crate::api::Servers::new(url, None);
        s
    }

    fn until(s: &mut State, done: impl Fn(&State) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !done(s) && Instant::now() < deadline {
            crate::stream::answers(s, &mut Tx::default());
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(done(s), "the answer did not arrive");
    }

    fn said(s: &State) -> Option<(Tone, &str)> {
        s.notice.as_ref().map(|notice| notice.said())
    }

    #[test]
    fn a_name_goes_out_trimmed_to_80_characters_and_an_empty_one_asks_for_the_automatic_title() {
        let rows = r#"{"sessions":[{"id":1,"title":"Renamed","name":"Mine","busy":false,"archived":false,"activeAt":3,"unseen":false}]}"#;
        let (url, requests) = stub::routed(&[
            ("/api/health", 200, "{}"),
            ("POST /api/sessions/title", 200, "{}"),
            ("GET /api/sessions", 200, rows),
        ]);
        let mut s = state(&url);
        start_rename(&mut s, 1);
        s.sessions.renaming.as_mut().unwrap().draft = TextEdit::new("x".repeat(100));
        save_name(&mut s);
        assert!(s.sessions.pending);
        let body = stub::next(&requests).json();
        assert_eq!(body["session"], 1);
        assert_eq!(
            body["title"].as_str().map(|title| title.chars().count()),
            Some(MAX_NAME)
        );
        until(&mut s, |s| s.sessions.renaming.is_none());
        assert!(!s.sessions.pending);
        assert_eq!(said(&s), Some((Tone::Success, "Session renamed")));
        assert_eq!(s.rows.len(), 1, "the list was read again");

        start_rename(&mut s, 1);
        assert_eq!(
            s.sessions.renaming.as_ref().unwrap().draft.text,
            "Mine",
            "the form starts from the name set by hand"
        );
        s.sessions.renaming.as_mut().unwrap().draft = TextEdit::new("");
        save_name(&mut s);
        let again = std::iter::from_fn(|| requests.recv_timeout(Duration::from_secs(10)).ok())
            .find(|request| request.line.starts_with("POST /api/sessions/title"))
            .expect("the second name reached the server");
        assert_eq!(again.json()["title"], "");
    }

    #[test]
    fn a_failed_rename_keeps_the_form_and_says_so() {
        let mut s = state("http://127.0.0.1:9");
        start_rename(&mut s, 1);
        save_name(&mut s);
        until(&mut s, |s| s.notice.is_some());
        assert_eq!(
            said(&s),
            Some((
                Tone::Error,
                "Could not rename the session. Please try again."
            ))
        );
        assert!(s.sessions.renaming.is_some() && !s.sessions.pending);
    }

    #[test]
    fn archiving_asks_the_server_shows_the_row_archived_and_offers_an_undo_that_brings_it_back() {
        let (url, requests) = stub::routed(&[
            ("/api/health", 200, "{}"),
            ("POST /api/sessions/archive", 200, "{}"),
        ]);
        let mut s = state(&url);
        set_archived(&mut s, 2, true);
        assert_eq!(
            stub::next(&requests).json(),
            serde_json::json!({"session": 2, "archived": true})
        );
        until(&mut s, |s| s.notice.is_some());
        assert_eq!(said(&s), Some((Tone::Success, "Session archived")));
        assert!(s.rows.iter().any(|row| row.id == 2 && row.archived));

        // The toast's Undo is the opposite request.
        let run = s
            .notice
            .as_ref()
            .and_then(|notice| notice.action_for_test())
            .expect("an Undo");
        run(&mut s, &mut Tx::default());
        assert_eq!(
            said(&s),
            Some((Tone::Info, "Undoing…")),
            "the toast says so while it is on its way"
        );
        assert_eq!(
            stub::next(&requests).json(),
            serde_json::json!({"session": 2, "archived": false})
        );
        until(&mut s, |s| {
            s.rows.iter().any(|row| row.id == 2 && !row.archived)
        });
        until(&mut s, |s| {
            matches!(said(s), Some((Tone::Success, "Session restored")))
        });
    }

    #[test]
    fn a_failed_archive_says_so_and_a_second_action_waits_while_one_is_on_its_way() {
        let mut s = state("http://127.0.0.1:9");
        set_archived(&mut s, 2, true);
        assert!(s.sessions.pending);
        // Refused at once: another request would race the first.
        set_archived(&mut s, 3, true);
        until(&mut s, |s| s.notice.is_some());
        assert_eq!(
            said(&s),
            Some((
                Tone::Error,
                "Could not update the archive. Please try again."
            ))
        );
        assert!(!s.rows.iter().any(|row| row.archived));
    }

    #[test]
    fn delete_asks_first_then_removes_the_row_and_sends_the_open_one_home() {
        let (url, requests) = stub::routed(&[
            ("/api/health", 200, "{}"),
            ("POST /api/sessions/delete", 200, "{}"),
        ]);
        let mut s = state(&url);
        ask_delete(&mut s, 1);
        let asked = s.sessions.deleting.as_ref().unwrap();
        assert_eq!(
            (asked.id, asked.title.as_str()),
            (1, "Fix the composer on the phone")
        );
        assert!(
            requests.recv_timeout(Duration::from_millis(300)).is_err(),
            "nothing is deleted by asking"
        );

        confirm_delete(&mut s);
        assert_eq!(
            stub::next(&requests).json(),
            serde_json::json!({"session": 1})
        );
        until(&mut s, |s| s.sessions.deleting.is_none());
        assert!(!s.rows.iter().any(|row| row.id == 1));
        assert_eq!(s.current, None, "the open session is gone: Home");
        assert_eq!(said(&s), Some((Tone::Success, "Session deleted")));
    }
}
