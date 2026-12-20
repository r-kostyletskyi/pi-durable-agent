//! The kit's `Button`, pressed by Return as every button of the app is.

use rune_kit::{Button, ButtonVariant};

use crate::theme::Theme;

pub fn plain(label: &str, variant: ButtonVariant) -> Button {
    Button::new(label).variant(variant).press_on_return(true)
}

/// A primary action, in the accent.
pub fn primary(t: &Theme, label: &str) -> Button {
    let (fill, ink) = (t.accent, t.on_accent);
    plain(label, ButtonVariant::Contrast).skin_with(move |skin| skin.fill(fill).ink(ink))
}
