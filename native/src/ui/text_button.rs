//! The kit's `Button`, pressed by Return as every button of the app is, and the sizes of a dialog's answers.

use rune::text;
use rune_kit::{Button, ButtonVariant, ControlSize};

use crate::theme::{Theme, text as type_, text::medium};

pub fn plain(label: &str, variant: ButtonVariant) -> Button {
    Button::new(label).variant(variant).press_on_return(true)
}

/// A primary action, in the accent.
pub fn primary(t: &Theme, label: &str) -> Button {
    let (fill, ink) = (t.accent, t.on_accent);
    plain(label, ButtonVariant::Contrast)
        .skin_with(move |skin| skin.fill(fill).sheen(None).ink(ink))
}

/// The destructive answer of web's `AlertDialogAction`: `bg-danger text-canvas`.
pub fn destructive(t: &Theme, label: &str) -> Button {
    let (fill, ink) = (t.danger, t.canvas);
    plain(label, ButtonVariant::Contrast)
        .skin_with(move |skin| skin.fill(fill).sheen(None).ink(ink))
}

/// A dialog's answer at web's `Button` size: 15-point words (`text-interface`), medium when filled.
pub fn answer(button: Button, label: &str, filled: bool) -> Button {
    let label = label.to_owned();
    let font = if filled {
        medium(type_::INTERFACE)
    } else {
        type_::INTERFACE
    };
    button
        .control_size(ControlSize::ExtraLarge)
        .label_with(move |_, ink| text(label).font(font).color(ink))
}
