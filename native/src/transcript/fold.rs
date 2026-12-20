//! A disclosure, from Rune's headless one: the open ones are kept by key in `State::opened`, so a
//! row that scrolls out of the window and back keeps its fold.

use std::f32::consts::FRAC_PI_2;

use rune::{Color, El, Tx, icon};
use rune_kit::headless::Disclosure;

use crate::State;
use crate::ui::icons::CHEVRON_RIGHT;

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
    fold_with(s, key, label, header, |_| {}, body)
}

/// `fold`, that runs `opened` when the reader opens it, before the body is built: what the body draws
/// from is made then, not for every fold that might open.
pub fn fold_with(
    s: &State,
    key: &str,
    label: &str,
    header: El,
    opened: impl Fn(&mut State) + 'static,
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
                opened(s);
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
