//! What was sent, per session, for ArrowUp and ArrowDown to walk through: web's `history-store.ts` and
//! `use-history.ts`. The messages persist in the prefs (web's `localStorage`), written only when one is
//! sent; the walk's place is in memory.

use rune::prefs::Prefs;

use crate::persist::Writer;

/// Messages kept per session, and sessions kept, the least recently used going first: `history.json` stays
/// at most 50 x 100 messages however long the app is used.
const MAX: usize = 100;
const SESSIONS: usize = 50;
const KEY: &str = "sessions";

/// What was sent to each session, the most recently used session first, oldest message first within it.
pub struct History {
    writer: Writer,
    sessions: Vec<(u64, Vec<String>)>,
}

impl History {
    /// Reads `store` once; from then on it belongs to a writer thread, and is written only when a message is
    /// sent, never on the thread that draws.
    pub fn new(store: Prefs) -> Self {
        let sessions = store.get(KEY).unwrap_or_default();
        Self {
            writer: Writer::new(store),
            sessions,
        }
    }

    /// Waits until what was remembered is written: for the app's quit.
    pub fn flush(&self) {
        self.writer.flush();
    }

    pub fn of(&self, session: u64) -> &[String] {
        self.sessions
            .iter()
            .find(|(id, _)| *id == session)
            .map_or(&[], |(_, messages)| messages.as_slice())
    }

    /// Remembers a message sent to `session`: not twice in a row, and the session becomes the most recent.
    pub fn remember(&mut self, session: u64, text: &str) {
        if self.of(session).last().is_some_and(|last| last == text) {
            return;
        }
        let at = self.sessions.iter().position(|(id, _)| *id == session);
        let mut messages = at.map_or_else(Vec::new, |at| self.sessions.remove(at).1);
        messages.push(text.to_owned());
        messages.drain(..messages.len().saturating_sub(MAX));
        self.sessions.insert(0, (session, messages));
        self.sessions.truncate(SESSIONS);
        self.writer.set(KEY, self.sessions.clone());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrow {
    Up,
    Down,
}

/// Where a walk through the messages stands: which one, the draft to come back to, and what the walk
/// last put in the field, which says whether the person has typed since.
#[derive(Debug, PartialEq, Eq)]
pub struct Walk {
    at: usize,
    draft: String,
    shown: String,
}

/// What an arrow does to the field.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    /// Replace the field's text with this, caret at its end.
    Show(String),
    /// Nothing to show, but the caret must not jump to the end of the text.
    Swallow,
    /// An ordinary caret move.
    Pass,
}

/// One arrow press with the caret at `caret` (byte offsets, ordered) in `text`. Only the first line (up)
/// and the last (down) of a collapsed caret leave the text for the history.
pub fn step(
    past: &[String],
    walk: &mut Option<Walk>,
    arrow: Arrow,
    text: &str,
    caret: (usize, usize),
) -> Step {
    let (from, to) = caret;
    let edge = match arrow {
        Arrow::Up => !text[..from].contains('\n'),
        Arrow::Down => !text[to..].contains('\n'),
    };
    if from != to || !edge {
        return Step::Pass;
    }
    // A walk the person has typed into is over: this press starts a new one.
    if walk.as_ref().is_some_and(|walk| walk.shown != text) {
        *walk = None;
    }
    match arrow {
        Arrow::Up => {
            // At the oldest, or with nothing sent yet, the key is still the history's: the caret stays.
            let at = match walk.as_ref() {
                None => past.len().checked_sub(1),
                Some(walk) => walk.at.checked_sub(1),
            };
            let Some(shown) = at.and_then(|at| past.get(at)) else {
                return Step::Swallow;
            };
            let draft = walk
                .take()
                .map_or_else(|| text.to_owned(), |walk| walk.draft);
            *walk = Some(Walk {
                at: at.unwrap_or_default(),
                draft,
                shown: shown.clone(),
            });
            Step::Show(shown.clone())
        }
        Arrow::Down => {
            let Some(held) = walk.as_mut() else {
                return Step::Pass;
            };
            if let Some(newer) = past.get(held.at + 1) {
                held.at += 1;
                held.shown.clone_from(newer);
                return Step::Show(newer.clone());
            }
            // Past the newest: back to what was being written, and the walk is over.
            Step::Show(walk.take().map_or_else(String::new, |walk| walk.draft))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn past(texts: &[&str]) -> Vec<String> {
        texts.iter().map(|text| (*text).to_owned()).collect()
    }

    /// Presses `arrow` with the caret at the end of `text`; returns what the field shows after.
    fn press(past: &[String], walk: &mut Option<Walk>, arrow: Arrow, text: &str) -> (Step, String) {
        let end = text.len();
        let step = step(past, walk, arrow, text, (end, end));
        let shown = match &step {
            Step::Show(shown) => shown.clone(),
            _ => text.to_owned(),
        };
        (step, shown)
    }

    #[test]
    fn up_walks_back_through_the_messages_and_down_returns_to_the_draft() {
        let past = past(&["one", "two", "three"]);
        let mut walk = None;
        let (_, text) = press(&past, &mut walk, Arrow::Up, "my draft");
        assert_eq!(text, "three");
        let (_, text) = press(&past, &mut walk, Arrow::Up, &text);
        assert_eq!(text, "two");
        let (_, text) = press(&past, &mut walk, Arrow::Up, &text);
        assert_eq!(text, "one");
        // The oldest: nothing further, and the caret stays put.
        let (step, text) = press(&past, &mut walk, Arrow::Up, &text);
        assert_eq!((step, text.as_str()), (Step::Swallow, "one"));

        let (_, text) = press(&past, &mut walk, Arrow::Down, &text);
        assert_eq!(text, "two");
        let (_, text) = press(&past, &mut walk, Arrow::Down, &text);
        assert_eq!(text, "three");
        let (_, text) = press(&past, &mut walk, Arrow::Down, &text);
        assert_eq!(text, "my draft");
        assert_eq!(walk, None);
        // Not walking: Down is an ordinary key.
        assert_eq!(press(&past, &mut walk, Arrow::Down, &text).0, Step::Pass);
    }

    #[test]
    fn only_a_collapsed_caret_on_the_first_or_last_line_leaves_the_text() {
        let past = past(&["old"]);
        let text = "one\ntwo";
        let mut walk = None;
        // Up from the second line, and down from the first, move the caret.
        assert_eq!(step(&past, &mut walk, Arrow::Up, text, (6, 6)), Step::Pass);
        assert_eq!(
            step(&past, &mut walk, Arrow::Down, text, (1, 1)),
            Step::Pass
        );
        // A selection is not a caret.
        assert_eq!(step(&past, &mut walk, Arrow::Up, text, (0, 3)), Step::Pass);
        assert_eq!(
            step(&past, &mut walk, Arrow::Up, text, (1, 1)),
            Step::Show("old".into())
        );
    }

    #[test]
    fn with_no_history_up_is_swallowed_and_typing_ends_a_walk() {
        let mut walk = None;
        assert_eq!(press(&[], &mut walk, Arrow::Up, "x").0, Step::Swallow);

        let past = past(&["a", "b"]);
        let (_, text) = press(&past, &mut walk, Arrow::Up, "");
        assert_eq!(text, "b");
        // The person edits the recalled message: the next Up starts over from it, keeping it as the draft.
        let (_, text) = press(&past, &mut walk, Arrow::Up, "b!");
        assert_eq!(text, "b");
        let (_, text) = press(&past, &mut walk, Arrow::Down, &text);
        assert_eq!(text, "b!");
    }

    #[test]
    fn the_history_never_repeats_the_last_message_and_keeps_the_newest_hundred() {
        let mut history = History::new(Prefs::memory());
        for text in ["a", "b", "b", "a"] {
            history.remember(1, text);
        }
        assert_eq!(history.of(1), ["a", "b", "a"]);

        for n in 0..MAX + 5 {
            history.remember(2, &n.to_string());
        }
        let kept = history.of(2);
        assert_eq!(kept.len(), MAX);
        assert_eq!((kept[0].as_str(), kept[MAX - 1].as_str()), ("5", "104"));
    }

    #[test]
    fn only_the_fifty_most_recently_used_sessions_are_kept_and_they_survive_a_restart() {
        let dir = std::env::temp_dir().join(format!("pi-durable-history-{}", std::process::id()));
        let file = dir.join("history.json");
        let mut history = History::new(Prefs::at(&file));
        for session in 0..SESSIONS as u64 + 3 {
            history.remember(session, "hello");
        }
        assert!(
            history.of(0).is_empty() && history.of(2).is_empty(),
            "the oldest went"
        );
        assert_eq!(history.of(3), ["hello"]);
        // Using a session again keeps it ahead of the ones left alone.
        history.remember(3, "again");
        history.remember(99, "newest");
        assert_eq!(history.sessions.len(), SESSIONS);
        assert_eq!(history.sessions[0].0, 99);
        assert_eq!(
            history.sessions[1],
            (3, vec!["hello".into(), "again".into()])
        );
        assert!(
            history.of(4).is_empty(),
            "the least recently used of the rest was dropped"
        );

        history.flush();
        let again = History::new(Prefs::at(&file));
        assert_eq!(again.of(3), ["hello", "again"]);
        assert_eq!(again.sessions.len(), SESSIONS);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn messages_are_remembered_per_session() {
        let mut history = History::new(Prefs::memory());
        history.remember(1, "first");
        history.remember(2, "elsewhere");
        history.remember(1, "second");
        assert_eq!(history.of(1), ["first", "second"]);
        assert_eq!(history.of(2), ["elsewhere"]);
        assert!(history.of(3).is_empty());
    }
}
