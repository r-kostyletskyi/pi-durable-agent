//! What a person does to a waiting message, as web's `queued-actions.ts`: ✕ takes it out of `pi.inbox`
//! so the agent never reads it; ✎ does that and puts it back in the composer, with its mode and files, to be
//! changed and sent again.

use super::notice::{self, Tone};
use super::send_modes::SendMode;
use crate::protocol::ClientQueued;
use crate::quote::split_quote;
use crate::stream::Frame;
use crate::{State, api};

/// Where a withdrawal got to, from the server's answer.
#[derive(Debug, PartialEq, Eq)]
pub enum Withdrawal {
    /// It is out of the queue; the agent never reads it.
    Taken,
    /// The agent has it already (`already_placed`, `settled`, `not_found`).
    Placed,
    /// The call failed.
    Failed,
}

impl Withdrawal {
    pub fn of(answer: &Result<String, String>) -> Self {
        match answer.as_deref() {
            Ok("aborted") => Self::Taken,
            Ok(_) => Self::Placed,
            Err(_) => Self::Failed,
        }
    }
}

/// Asks the server to take `item` out of the queue, off the UI thread; `edit` puts it back in the composer
/// once it is out.
pub fn withdraw(s: &State, session: u64, item: ClientQueued, edit: bool) {
    let servers = s.servers.clone();
    let outbox = s.outbox.clone();
    let waker = s.waker.clone();
    std::thread::spawn(move || {
        let answer = api::withdraw(&servers.current(), session, item.id);
        if outbox
            .send(Frame::Withdrawn {
                session,
                item,
                edit,
                answer,
            })
            .is_ok()
            && let Some(wake) = waker
        {
            wake();
        }
    });
}

/// The server's answer to a withdrawal; whether it changed anything on screen (a message out of the queue
/// shows by the next `live` frame, not by this answer).
pub fn withdrawn(
    s: &mut State,
    tx: &mut rune::Tx,
    session: u64,
    item: &ClientQueued,
    edit: bool,
    answer: &Result<String, String>,
) -> bool {
    let said = match Withdrawal::of(answer) {
        Withdrawal::Taken if edit => return back(s, tx, session, item),
        Withdrawal::Taken => return false,
        Withdrawal::Placed => "The agent is already reading that message",
        Withdrawal::Failed => "Could not take that message back",
    };
    notice::say(s, tx, Tone::Error, said);
    true
}

/// `rest` below what is being written, as one more paragraph; whether there was a draft to go below.
pub fn merged(draft: &str, rest: &str) -> (String, bool) {
    let draft = draft.trim();
    if draft.is_empty() {
        (rest.to_owned(), false)
    } else {
        (format!("{draft}\n\n{rest}"), true)
    }
}

/// A message taken out of the queue goes back in the composer: a quote as a quote, not as the `>` lines it
/// was sent as, its mode and files with it, and the draft already there stays above it. Whether the screen
/// shows it: a session that is not open keeps it for when it is.
pub fn back(s: &mut State, tx: &mut rune::Tx, session: u64, item: &ClientQueued) -> bool {
    let written = split_quote(&item.text);
    for quote in written.iter().flat_map(|(quotes, _)| quotes) {
        s.quotes.add(session, quote);
    }
    let rest = written.map_or_else(|| item.text.clone(), |(_, rest)| rest);
    let (next, below) = merged(super::draft_of(s, session), &rest);
    if below {
        notice::say(s, tx, Tone::Info, "Added below what you were writing");
    }
    super::set_draft(s, session, &next);
    s.files.add_sent(session, &item.files);
    let open = s.current == Some(session);
    if open {
        s.mode = SendMode::of_queued(item.mode);
        tx.focus("draft", true);
    }
    open || below
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_aborted_is_a_message_out_of_the_queue() {
        let answer = |result: &str| Withdrawal::of(&Ok(result.to_owned()));
        assert_eq!(answer("aborted"), Withdrawal::Taken);
        for placed in ["already_placed", "settled", "not_found"] {
            assert_eq!(answer(placed), Withdrawal::Placed, "{placed}");
        }
        assert_eq!(Withdrawal::of(&Err("down".into())), Withdrawal::Failed);
    }

    #[test]
    fn an_edited_message_goes_below_the_draft_as_one_more_paragraph() {
        assert_eq!(merged("", "back"), ("back".to_owned(), false));
        assert_eq!(merged("  \n ", "back"), ("back".to_owned(), false));
        assert_eq!(
            merged("what I was writing \n", "back"),
            ("what I was writing\n\nback".to_owned(), true)
        );
    }
}
