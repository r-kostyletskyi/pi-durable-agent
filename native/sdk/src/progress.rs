//! Web's `Progress`: a 4-point track in `raised`, filled from the left in `ink`.

use rune::{Color, El, el};

use crate::theme::Theme;

/// `fill` is clamped to 0..=1: a share past full draws a full track, never past it.
pub fn view(t: &Theme, fill: f64, ink: Color, width: f32) -> El {
    let filled = width * fill.clamp(0.0, 1.0) as f32;
    el().w(width)
        .h(4.0)
        .fill(t.raised)
        .child(el().w(filled).h(4.0).fill(ink))
}
