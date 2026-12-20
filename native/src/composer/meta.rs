//! What extensions say about this conversation, under the composer (web's `meta.tsx` and the
//! `StatusField` of `ui/status-fields.tsx`). The server sends each field as data and the screen draws it
//! the same way whoever wrote it: a label, a meter, the text, and a title shown on hover.

use rune::{El, row};

use crate::protocol::ClientStatus;
use crate::ui::status_field;
use crate::{State, extensions};

/// The place on the screen these fields are for.
const SLOT: &str = "composer";
/// Web's `h-6`: the line is as tall as its fields.
const HEIGHT: f32 = 24.0;

/// The native halves' items of the line come first, then the server's fields, as web's.
pub fn view(s: &State, layer: &mut Vec<El>) -> Option<El> {
    let items = extensions::status_views(s, SLOT, layer);
    let fields: Vec<&ClientStatus> = s
        .conversation
        .live
        .status()
        .iter()
        .filter(|field| field.slot == SLOT)
        .collect();
    (!fields.is_empty() || !items.is_empty()).then(|| {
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
            .children(items)
            .children(fields.into_iter().map(|field| {
                let key = format!("composer-status/{}", field.source);
                status_field::view(&s.theme, field, key, false).h(HEIGHT)
            }))
    })
}
