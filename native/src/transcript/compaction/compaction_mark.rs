use rune::{El, col, row};

use super::rule;
use crate::State;
use crate::theme::Theme;
use crate::transcript::badge::{Tone, badge};
use crate::transcript::fold::{chevron, fold};
use crate::ui::icons::LAYERS;
use crate::ui::markdown;

fn line(t: &Theme, summary: bool, open: bool) -> El {
    row()
        .w_full()
        .gap(12.0)
        .center_y()
        .child(rule::view(t))
        .child(
            badge(
                t,
                Tone::Raised,
                "earlier messages were compacted",
                Some(&LAYERS),
                false,
            )
            .children(summary.then(|| chevron(open, 12.0, t.ink))),
        )
        .child(rule::view(t))
}

/// Where a compaction cut the context: a line, and the summary the model was handed instead of
/// everything above it. The messages above stay on screen: they are the conversation, they are just
/// no longer what is sent.
pub fn view(s: &State, turn_key: &str, summary: Option<&str>) -> El {
    let t = &s.theme;
    let key = format!("{turn_key}:compaction");
    let Some(summary) = summary else {
        return line(t, false, false);
    };
    let (trigger, body) = fold(
        s,
        &key,
        "earlier messages were compacted",
        line(t, true, s.opened.contains(&key)),
        || {
            col()
                .w_full()
                .px(12.0)
                .py(10.0)
                .fill(t.panel)
                .border(1.0, t.edge_soft)
                .border_layout()
                .child(markdown::view(
                    s,
                    &format!("{key}:summary"),
                    summary,
                    false,
                    false,
                    // The box's 12 points of padding on each side and its border.
                    26.0,
                ))
        },
    );
    col().w_full().gap(8.0).child(trigger).children(body)
}
