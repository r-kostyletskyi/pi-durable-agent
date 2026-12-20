//! The state of the app, not of one conversation (web's `status-bar.tsx`): a 28-point row under the frame
//! with the sessions status on the left, the extensions' fields in three places, and the settings gear.

use rune::{El, col, row};

use pi_durable_agent_native_sdk::StatusCx;

use super::{sessions_status, settings};
use crate::protocol::ClientStatus;
use crate::theme::SM;
use crate::ui::icon_button::{self, ICON_SM};
use crate::ui::icons::SETTINGS;
use crate::ui::status_field;
use crate::{State, extensions};

/// Web's `h-7`, and `h-11` for a finger.
const HEIGHT: f32 = 28.0;
const HEIGHT_TOUCH: f32 = 44.0;

/// The fields of one place, in the order the server sent them.
fn at<'a>(s: &'a State, slot: &'a str) -> impl Iterator<Item = &'a ClientStatus> {
    s.conversation
        .live
        .status()
        .iter()
        .filter(move |field| field.slot == slot)
}

/// The fields of a side, which give way to the state and the gear: what does not fit is cut at its cell, as
/// web's `overflow-hidden` has it, instead of drawing over the middle.
fn clipped(fields: Vec<El>) -> El {
    row()
        .min_w(0.0)
        .shrink()
        .gap(12.0)
        .center_y()
        .clip_rounded(0.0)
        .children(fields)
}

pub fn view(s: &State, window_width: f32, touch: bool) -> El {
    let t = &s.theme;
    let compact = window_width < SM;
    let mut layer = Vec::new();
    let status = StatusCx { session: s.current };
    // Web's order: the native halves' items, then the server's fields.
    let fields = |slot: &'static str| {
        extensions::status_items(s, slot)
            .into_iter()
            .filter_map(|(krate, item)| {
                (item.view)(&status)
                    .map(|el| el.key(format!("status-bar/{slot}/{krate}:{}", item.id)))
            })
            .chain(at(s, slot).map(|field| {
                let key = format!("status-bar/{slot}/{}", field.source);
                status_field::view(t, field, key, compact)
            }))
            .collect::<Vec<_>>()
    };

    let left = row()
        .key("status-start")
        .grow(1.0)
        .min_w(0.0)
        .gap(12.0)
        .center_y()
        .child(sessions_status::view(s, window_width, &mut layer))
        .child(clipped(fields("start")));
    let middle = row()
        .key("status-center")
        .gap(12.0)
        .center_y()
        .children(fields("center"));
    // A phone keeps the state and the settings: five fields around its cell drew over the state.
    let right = row()
        .key("status-end")
        .grow(1.0)
        .min_w(0.0)
        .gap(12.0)
        .justify_end()
        .center_y()
        .children((!compact).then(|| clipped(fields("end"))))
        .child(
            icon_button::view(
                t,
                "settings",
                "Settings",
                &SETTINGS,
                ICON_SM,
                Some(s.shell.settings),
            )
            .on_press(settings::open),
        );
    col()
        .key("status-bar")
        .w_full()
        .child(
            row()
                .w_full()
                .h(if touch { HEIGHT_TOUCH } else { HEIGHT })
                .px(12.0)
                .gap(12.0)
                .center_y()
                .fill(t.panel)
                .border_sides([1.0, 0.0, 0.0, 0.0], t.edge_soft)
                // Web's `overflow-hidden`: a field that does not fit is cut at the bar.
                .clip_rounded(0.0)
                .child(left)
                .child(middle)
                .child(right),
        )
        .children(layer)
}
