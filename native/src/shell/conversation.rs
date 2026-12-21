//! The conversation's place: its header, its transcript and the composer under it; the home page when no
//! session is open.

use rune::{Cx, El, col, el, row, text};

use super::home;
use crate::theme::{HEADER, text as type_, text::medium};
use crate::ui::icon_button::{self, ICON_SM};
use crate::ui::icons::PANEL_LEFT;
use crate::ui::status_field;
use crate::{State, composer, transcript};

/// The place on the screen these fields are for: a small line under the title.
const BELOW: &str = "title";

/// The button that opens the session list over the conversation, on a narrow window (web's `lg:hidden`).
pub fn sessions_button(s: &State) -> El {
    icon_button::view(
        &s.theme,
        "open-drawer",
        "Sessions",
        &PANEL_LEFT,
        ICON_SM,
        None,
    )
    .on_press(|s: &mut State| s.shell.drawer.open())
}

/// `narrow`: the session list is a drawer, opened from this header.
pub fn view(s: &State, cx: &mut Cx<State>, narrow: bool, lights: f32) -> El {
    let Some(id) = s.current else {
        return home::view(s, narrow, lights);
    };
    // Until the list streams its row the session is a new one, as web's `title ?? "New session"`.
    let title = s
        .rows
        .iter()
        .find(|row| row.id == id)
        .and_then(|row| row.title.as_deref());
    let t = &s.theme;
    let mut layer = Vec::new();
    // Web's order: the native halves' items, then the server's fields.
    let mut below = crate::extensions::status_views(s, BELOW, &mut layer);
    below.extend(
        s.conversation
            .live
            .status()
            .iter()
            .filter(|field| field.slot == BELOW)
            .map(|field| {
                let key = format!("title-status/{}", field.source);
                status_field::view(t, field, key, false)
            }),
    );
    let title = text(title.unwrap_or("New session"))
        .font(medium(type_::INTERFACE))
        .color(t.ink)
        .max_lines(1)
        .shrink();
    let items = crate::extensions::status_views(s, "header", &mut layer);
    let header =
        if narrow {
            // A phone has no width for the title, its line and the header's items side by side: the items go under.
            let second = (!below.is_empty() || !items.is_empty()).then(|| {
                row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(
                        row()
                            .gap(8.0)
                            .center_y()
                            .min_w(0.0)
                            .shrink()
                            .clip_rounded(0.0)
                            .children(below),
                    )
                    .child(el().grow(1.0))
                    .children(items)
            });
            col()
                .key("conversation-header")
                .w_full()
                .min_h(HEADER)
                .px(12.0)
                .py(4.0)
                .pl(12.0_f32.max(lights + 8.0))
                .gap(4.0)
                .border_sides([0.0, 0.0, 1.0, 0.0], t.edge_soft)
                .window_drag()
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .child(sessions_button(s))
                        .child(title),
                )
                .children(second)
        } else {
            row()
                .key("conversation-header")
                .w_full()
                .min_h(HEADER)
                .px(12.0)
                .py(2.0)
                .pl(12.0_f32.max(lights + 8.0))
                .gap(8.0)
                .center_y()
                .border_sides([0.0, 0.0, 1.0, 0.0], t.edge_soft)
                .window_drag()
                .child(col().gap(2.0).min_w(0.0).shrink().child(title).children(
                    (!below.is_empty()).then(|| row().gap(8.0).center_y().children(below)),
                ))
                .child(el().grow(1.0))
                .children(items)
        };
    let touch = cx.touch_controls();
    let page = crate::extensions::page(
        s,
        &pi_durable_agent_native_sdk::PageCx { touch },
        &mut layer,
    );
    let body = match page {
        Some(page) => vec![page],
        None => vec![transcript::view(s), composer::view(s, cx, id)],
    };
    col()
        .key("conversation")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h_full()
        .fill(t.canvas)
        .child(header)
        .children(body)
        .children(layer)
}
