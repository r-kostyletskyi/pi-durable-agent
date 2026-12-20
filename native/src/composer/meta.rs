//! What extensions say about this conversation, under the composer (web's `meta.tsx` and the
//! `StatusField` of `ui/status-fields.tsx`). The server sends each field as data and the screen draws it
//! the same way whoever wrote it: a label, a meter, the text, and a title shown on hover.

use rune::{El, el, row, text};

use crate::State;
use crate::protocol::ClientStatus;
use crate::theme::{Theme, text as type_};

/// The place on the screen these fields are for.
const SLOT: &str = "composer";
/// Web's `h-6`: the line is as tall as its fields.
const HEIGHT: f32 = 24.0;
/// A meter's width, web's `w-9`, and height, `h-1`.
const METER: (f32, f32) = (36.0, 4.0);

pub fn view(s: &State) -> Option<El> {
    let fields: Vec<&ClientStatus> = s
        .conversation
        .live
        .status()
        .iter()
        .filter(|field| field.slot == SLOT)
        .collect();
    (!fields.is_empty()).then(|| {
        row()
            .key("composer-status")
            .w_full()
            .h(HEIGHT)
            .px(4.0)
            .gap(12.0)
            // Web's one line that wraps out of sight: a field that does not fit is hidden whole, never cut.
            .flex_wrap()
            .clip_rounded(0.0)
            .justify_center()
            .center_y()
            .children(fields.into_iter().map(|field| field_view(&s.theme, field)))
    })
}

/// A meter's fill colour: the accent, or the tone the field says it is over its own line in.
fn tone(t: &Theme, meter: &crate::protocol::StatusMeter) -> rune::Color {
    match meter.tone.as_deref() {
        Some("warn") => t.warn,
        Some("danger") => t.danger,
        _ => t.accent,
    }
}

fn field_view(t: &Theme, field: &ClientStatus) -> El {
    let word = |words: &str| text(words.to_owned()).font(type_::CODE).color(t.faint);
    let readout = row()
        .key(format!("composer-status/{}", field.source))
        .h(HEIGHT)
        .gap(6.0)
        .center_y()
        .children(field.label.as_deref().map(word))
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
