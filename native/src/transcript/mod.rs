//! One conversation's transcript, read-only, as `web/src/transcript/transcript.tsx` draws it: the
//! turns, each the person's message and the answer with its thinking and tool calls folded into
//! activity groups, then the model's retry, then a compaction running or failed. The turns are the rows of a virtual list:
//! only those on screen are built, an older page lands above the reader's row without moving it, and
//! the list follows its bottom while the reader is there (`stick_bottom`).
//!
//! A tool call is a line that opens into its body (`activity/step_body.rs`), pictures a group's calls
//! returned sit under it, and words selected in an answer can be quoted into the composer.

mod activity;
mod badge;
mod compaction;
mod fold;
mod loading;
mod retrying_mark;
pub mod selection_quote;
mod turn;

use std::borrow::Cow;

use rune::{El, GrowthSpec, ScrollPos, ScrollSource, ScrollSpec, Tx, col, text};
use rune_kit::ScrollBar;

use crate::theme::text as type_;
use crate::{State, api};

/// The height a turn is taken to have until it is on screen.
const TURN_ESTIMATE: f32 = 120.0;

/// What a row of the list is.
enum Row {
    /// The room above the oldest turn while older entries remain, or why they did not come.
    Older,
    Turn(usize),
    /// The model's attempt failed and waits to be retried, after the last turn.
    Retry,
    /// A compaction running or failed, after the last turn.
    Compaction,
    /// Nothing to show yet: the conversation is on its way, or empty.
    Empty,
}

fn row_at(s: &State, at: usize) -> Row {
    let c = &s.conversation;
    let older = usize::from(shows_older(s));
    let turns = c.turn_count();
    let retry = usize::from(c.live.retry.is_some());
    if at < older {
        Row::Older
    } else if at < older + turns {
        Row::Turn(at - older)
    } else if at < older + turns + retry {
        Row::Retry
    } else if c.live.compacting || c.live.compaction_failed.is_some() {
        Row::Compaction
    } else {
        Row::Empty
    }
}

fn row_count(s: &State) -> usize {
    let c = &s.conversation;
    let tail = usize::from(c.live.compacting || c.live.compaction_failed.is_some())
        + usize::from(c.live.retry.is_some());
    let empty = usize::from(c.turn_count() == 0 && tail == 0);
    usize::from(shows_older(s)) + c.turn_count() + tail + empty
}

fn shows_older(s: &State) -> bool {
    !s.conversation.entries.is_empty() && s.conversation.older != crate::paging::Older::Exhausted
}

fn row_key(s: &State, at: usize) -> Cow<'_, str> {
    match row_at(s, at) {
        Row::Older => "older".into(),
        Row::Turn(at) => s.conversation.span(at).0.key().into(),
        Row::Retry => "retry".into(),
        Row::Compaction => "compaction".into(),
        Row::Empty => "empty".into(),
    }
}

fn row_view(s: &State, at: usize) -> El {
    let (t, c) = (&s.theme, &s.conversation);
    match row_at(s, at) {
        Row::Older => match c.older {
            crate::paging::Older::Failed { .. } => text("The older messages did not arrive.")
                .font(type_::META)
                .color(t.danger)
                .w_full(),
            _ => loading::older_room(t, s.viewport.1),
        }
        // The room is not a turn: prepending below it holds the reader's turn, not the room.
        .no_scroll_anchor(),
        Row::Turn(at) => {
            let (span, newest) = c.span(at);
            turn::view(s, span, newest)
        }
        Row::Retry => match &c.live.retry {
            Some(retry) => retrying_mark::view(s, retry),
            None => col(),
        },
        Row::Compaction if c.live.compacting => {
            compaction::compacting(t, c.live.compaction_retrying)
        }
        Row::Compaction => match &c.live.compaction_failed {
            Some(failed) => compaction::failed(s, &failed.error),
            None => col(),
        },
        Row::Empty if c.session.is_none() => loading::turn(t),
        Row::Empty => text("Nothing here yet. Ask something.")
            .font(type_::INTERFACE)
            .color(t.faint)
            .w_full(),
    }
}

pub fn view(s: &State) -> El {
    col()
        .key("transcript")
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec::stick_bottom())
        .on_scroll_offset_state(|s: &mut State, pos: ScrollPos, tx: &mut Tx| {
            // Two screens from the top the older page is asked for, so a flick upward does not reach the
            // top before it lands.
            let (asked, shown) = (s.conversation.older, s.viewport);
            s.viewport = (pos.viewport[0], pos.viewport[1]);
            if s.viewport.0 != shown.0 {
                crate::ui::diff::follow_width(s);
            }
            if pos.offset[1] < pos.viewport[1] * 2.0 {
                let by_user = matches!(pos.source, ScrollSource::Direct | ScrollSource::Momentum);
                ask_older(s, by_user, tx.clock());
            }
            // Scrolling alone changes nothing the view draws; a new viewport height does (the older room).
            if s.conversation.older == asked && s.viewport == shown {
                tx.live_only();
            }
        })
        .child(
            col()
                .w_full()
                .items_center()
                // Content no taller than the viewport cannot scroll, so no scroll report hears it
                // change: web's "tail too short to scroll" check.
                .on_layout_tx(|s: &mut State, [.., height], tx: &mut Tx| {
                    let asked = s.conversation.older;
                    if height <= s.viewport.1 {
                        ask_older(s, false, tx.clock());
                    }
                    if s.conversation.older == asked {
                        tx.live_only();
                    }
                })
                .child(
                    s.width
                        .cap(col().key("turns").w_full())
                        .padding(16.0)
                        .gap(16.0)
                        .growth(GrowthSpec::default())
                        .virtual_rows(row_count(s), TURN_ESTIMATE, row_key, row_view),
                ),
        )
        .scroll_bar(s.theme.kit())
}

/// Asks for the page above the oldest entry, off the UI thread, if the state says one is due.
fn ask_older(s: &mut State, by_user: bool, now: f64) {
    // A headless test has no waker, and reaches no server.
    let Some(session) = s.conversation.session.filter(|_| s.waker.is_some()) else {
        return;
    };
    let Some((before, attempt)) = s.conversation.near_top(by_user, now) else {
        return;
    };
    s.older.request(s.servers.clone(), move |servers| {
        (attempt, api::history(&servers.current(), session, before))
    });
}

#[cfg(test)]
mod tests;
