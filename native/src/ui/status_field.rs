//! One field an extension adds to a status place (web's `StatusField` of `ui/status-fields.tsx`). The server
//! sends it as data and the screen draws it the same way whoever wrote it, in the status bar and under the
//! composer alike: a label, a meter, the text, and a title shown on hover.

use rune::{El, el, row, text};

use crate::protocol::{ClientStatus, StatusMeter};
use crate::theme::{Theme, text as type_};

/// A meter's width, web's `w-9`, and height, `h-1`.
const METER: (f32, f32) = (36.0, 4.0);

/// A meter's fill colour: the accent, or the tone the field says it is over its own line in.
fn tone(t: &Theme, meter: &StatusMeter) -> rune::Color {
    match meter.tone.as_deref() {
        Some("warn") => t.warn,
        Some("danger") => t.danger,
        _ => t.accent,
    }
}

/// `key` names it among its siblings. `compact` is a window under web's `sm`: a `center` field loses its label.
pub fn view(t: &Theme, field: &ClientStatus, key: String, compact: bool) -> El {
    let word = |words: &str| text(words.to_owned()).font(type_::CODE).color(t.faint);
    let label = field
        .label
        .as_deref()
        .filter(|_| !(compact && field.slot == "center"));
    let readout = row()
        .key(key)
        .gap(6.0)
        .center_y()
        .children(label.map(word))
        .children(field.meter.as_ref().map(|meter| {
            let (width, height) = METER;
            let fill = width * meter.fill.clamp(0.0, 1.0) as f32;
            el().w(width)
                .h(height)
                .fill(t.raised)
                .child(el().w(fill).h(height).fill(tone(t, meter)))
        }))
        .child(word(&field.text));
    match &field.title {
        Some(title) => readout.help(title.clone()),
        None => readout,
    }
}
