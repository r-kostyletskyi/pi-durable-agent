//! What an extension says outside any transcript, as a toast (web's `lib/notice.ts` and `session-alert.tsx`).
//! A notice about a session rides the session-list stream, which is open whether or not a session is on
//! screen, and the open session's own stream carries the ones about it. A notice about another session is a
//! toast whose press opens that session; one about the open session is not said twice.

use rune::Tx;

use crate::State;
use crate::composer::notice::{self, Tone};
use crate::protocol::{ExtensionNotice, NoticeLevel};

/// How a notice from the list stream is told: as it comes, as one session's own toast, or not at all.
#[derive(Debug, PartialEq, Eq)]
pub enum Target {
    Plain {
        tone: Tone,
        message: String,
    },
    Session {
        tone: Tone,
        session: u64,
        title: String,
        description: Option<String>,
    },
    Silent,
}

fn tone(level: NoticeLevel) -> Tone {
    match level {
        NoticeLevel::Success => Tone::Success,
        NoticeLevel::Error => Tone::Error,
    }
}

/// Web's `noticeTarget`: the session on screen already shows what a notice about it would say, so that one
/// stays silent.
pub fn target(notice: &ExtensionNotice, current: Option<u64>) -> Target {
    match notice.session {
        None => Target::Plain {
            tone: tone(notice.level),
            message: notice.message.clone(),
        },
        Some(session) if Some(session) == current => Target::Silent,
        Some(session) => Target::Session {
            tone: tone(notice.level),
            session,
            title: notice.message.clone(),
            description: notice.description.clone(),
        },
    }
}

/// A notice of the list stream; whether anything on screen changed. A notice about no session is not said
/// from here: web's `app.tsx` shows only a session's.
pub fn of_list(s: &mut State, tx: &mut Tx, notice: &ExtensionNotice) -> bool {
    match target(notice, s.current) {
        Target::Plain { .. } | Target::Silent => return false,
        Target::Session {
            tone,
            session,
            title,
            description,
        } => notice::say_session(s, tx, tone, session, title, description),
    }
    true
}

/// A notice of the open session's own stream, which web says as it comes.
pub fn of_session(s: &mut State, tx: &mut Tx, notice: &ExtensionNotice) -> bool {
    notice::say(s, tx, tone(notice.level), notice.message.clone());
    true
}
