use rune::{Align, El, col, row, text};

use super::rule;
use crate::State;
use crate::theme::text as type_;
use crate::transcript::badge::{Tone, badge};
use crate::transcript::fold::{chevron, fold};
use crate::transcript::icons::CIRCLE_ALERT;

/// A compaction that gave up: what came before is still what the model is sent, and the reason is worth reading.
pub fn view(s: &State, error: &str) -> El {
    let t = &s.theme;
    let key = "compaction-failed";
    let open = s.opened.contains(key);
    let line = row()
        .w_full()
        .gap(12.0)
        .center_y()
        .child(rule::view(t))
        .child(
            badge(
                t,
                Tone::Danger,
                "compaction failed",
                Some(&CIRCLE_ALERT),
                false,
            )
            .child(chevron(open, 12.0, t.danger)),
        )
        .child(rule::view(t));
    let (trigger, body) = fold(s, key, "compaction failed", line, || {
        text(error)
            .font(type_::META)
            .color(t.danger)
            .wrap()
            .w_full()
            .fill(t.danger.alpha(0.1))
            .px(12.0)
            .py(8.0)
            .align(Align::Center)
    });
    col().w_full().gap(8.0).child(trigger).children(body)
}
