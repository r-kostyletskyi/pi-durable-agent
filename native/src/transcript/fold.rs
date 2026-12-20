//! A disclosure, from Rune's headless one: the open ones are kept by key in `State::opened`, so a
//! row that scrolls out of the window and back keeps its fold.

use std::f32::consts::FRAC_PI_2;

use rune::{Color, El, Tx, icon};
use rune_kit::headless::Disclosure;

use super::icons::CHEVRON_RIGHT;
use crate::State;

/// A fold's trigger and, while it is open, its body. `key` names it for good: the handler keeps it,
/// never a row's place. Opening keeps the header where it is on screen, as web does by letting go of
/// the bottom: a fold the reader opens must not grow out from under them.
pub fn fold(
    s: &State,
    key: &str,
    label: &str,
    header: El,
    body: impl FnOnce() -> El,
) -> (El, Option<El>) {
    let owned = key.to_owned();
    let (trigger, content) = Disclosure::new(key, s.opened.contains(key))
        .label(label)
        .trigger(header)
        .content_with(body)
        .on_toggle_tx(move |s: &mut State, tx: &mut Tx| {
            if !s.opened.remove(&owned) {
                s.opened.insert(owned.clone());
            }
            tx.keep_on_screen(format!("{owned}-trigger"));
        })
        .build_parts();
    (trigger.focus_ring(1.0, -1.0, s.theme.accent), content)
}

/// The arrow of a fold, turned down while it is open.
pub fn chevron(open: bool, size: f32, ink: Color) -> El {
    icon(&CHEVRON_RIGHT, size)
        .color(ink)
        .icon_rotation(if open { FRAC_PI_2 } else { 0.0 })
}
