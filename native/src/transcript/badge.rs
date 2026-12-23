//! Web's `Badge`: a small label in a box, its wash and outline from one role.

use rune::{Color, El, Icon, icon, row, text};

use crate::theme::{Theme, text as type_};

pub enum Tone {
    Warn,
    Danger,
    /// The raised surface with ink text: web's `raised`.
    Raised,
}

/// `mono`: web's badges are mono; the compaction pills hold a sentence and are sans.
pub fn badge(
    t: &Theme,
    tone: Tone,
    label: impl Into<String>,
    mark: Option<&'static Icon>,
    mono: bool,
) -> El {
    let (ink, fill, edge): (Color, Color, Color) = match tone {
        Tone::Warn => (t.warn, t.warn.alpha(0.15), t.warn.alpha(0.4)),
        Tone::Danger => (t.danger, t.danger.alpha(0.15), t.danger.alpha(0.4)),
        Tone::Raised => (t.ink, t.raised, t.edge),
    };
    let font = if mono { type_::CODE } else { type_::META };
    row()
        .h(20.0)
        .px(8.0)
        .gap(4.0)
        .center_y()
        .fill(fill)
        .border(1.0, edge)
        .children(mark.map(|mark| icon(mark, 12.0).color(ink)))
        .child(text(label.into()).font(font).color(ink).max_lines(1))
}
