//! A text button of a dialog's footer: web's `Button`, whose weight here is medium.

use rune::{El, el, text};

use crate::theme::{Theme, text as type_, text::medium};

/// The caller adds `fill` for a primary one and `on_press`.
pub fn view(t: &Theme, key: &str, label: &str, ink: rune::Color) -> El {
    el().key(key)
        .role("button")
        .label(label.to_owned())
        .px(12.0)
        .py(6.0)
        .hover_fill(t.raised)
        .focusable(true)
        .keyboard_focus_only()
        .press_on_return()
        .child(
            text(label.to_owned())
                .font(medium(type_::INTERFACE))
                .color(ink),
        )
}
