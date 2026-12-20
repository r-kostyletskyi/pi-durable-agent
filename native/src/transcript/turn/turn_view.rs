//! One turn: the compaction that opened it, the person's message, then the answer.

use rune::{El, col};

use super::{answer_header, error_notice, user_message};
use crate::State;
use crate::transcript::{activity, compaction};
use crate::turns::{Item, Span, turn};
use crate::ui::markdown;

pub fn view(s: &State, span: Span, newest: bool) -> El {
    let c = &s.conversation;
    let turn = turn(&c.entries, span, newest, &c.live);
    // The answer's own gap, 10 pt, is tighter than the turn's.
    let answer = (!(turn.items.is_empty() && !turn.live)).then(|| {
        col()
            .w_full()
            .gap(10.0)
            .children((turn.stats.is_some() || turn.live).then(|| answer_header::view(s, &turn)))
            .children(turn.items.iter().map(|item| item_view(s, item)))
    });
    col()
        .w_full()
        .gap(12.0)
        .children(
            turn.compacted
                .map(|compacted| compaction::mark(s, &turn.key, compacted.summary)),
        )
        .children(
            turn.user
                .map(|user| user_message::view(s, &format!("{}/user", turn.key), user)),
        )
        .children(answer)
}

fn item_view(s: &State, item: &Item) -> El {
    match item {
        Item::Activity(group) => activity::group(s, group),
        Item::Error { key, text } => error_notice::view(&s.theme, key, text),
        Item::Reply {
            key,
            text,
            streaming,
        } => markdown::view(s, key, text, *streaming, true, 0.0),
    }
}
