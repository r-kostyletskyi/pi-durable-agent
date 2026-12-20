//! Web's `Switch`: a square 36 by 20 track, the `edge` role off and the accent on, a square `canvas` thumb 16 points
//! across with 2 around it. `rune-kit`'s own `Switch` is a capsule whose radius no setting reaches.

use rune::{El, el};
use rune_kit::headless::Switch;

use crate::State;
use crate::theme::Theme;

const WIDTH: f32 = 36.0;
const HEIGHT: f32 = 20.0;
const THUMB: f32 = 16.0;
const INSET: f32 = 2.0;

/// The switch under `key`, named `label` for assistive technology; `on_toggle` asks for the other state.
pub fn view(
    t: &Theme,
    key: String,
    label: String,
    on: bool,
    on_toggle: impl Fn(&mut State) + 'static,
) -> El {
    let x = if on { WIDTH - INSET - THUMB } else { INSET };
    let thumb = el()
        .key("thumb")
        .size(THUMB, THUMB)
        .absolute(x, INSET)
        .fill(t.canvas);
    let track = el()
        .size(WIDTH, HEIGHT)
        .fill(if on { t.accent } else { t.edge })
        .child(thumb);
    Switch::new(on, track)
        .label(label)
        .on_toggle(on_toggle)
        .build()
        .key(key)
}
