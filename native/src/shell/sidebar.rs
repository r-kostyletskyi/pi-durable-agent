//! The session list: beside the conversation on a wide window, the drawer's content on a narrow one.

use rune::tok::{self, type_};
use rune::{El, GrowthSpec, ScrollSpec, col, row, text};

use super::BAR;
use crate::{State, Status, load};

/// Web's sidebar width, `--sidebar-w`'s default.
pub const WIDTH: f32 = 264.0;
/// The drawer leaves a strip of the conversation showing, to tap it closed.
pub const DRAWER_WIDTH: f32 = 300.0;

pub fn view(s: &State, lights: f32, width: f32) -> El {
    let t = tok::theme(true);
    let header = row()
        .w_full()
        .h(BAR)
        .pl(16.0_f32.max(lights + 8.0))
        .center_y()
        .window_drag()
        .child(text("Sessions").font(type_::TITLE).color(t.text));
    let body = match &s.status {
        Status::Loading => text("Loading sessions…")
            .font(type_::BODY)
            .color(t.text_secondary)
            .px(16.0),
        Status::Failed(error) => text(format!("{}: {error}. Tap to try again.", s.server))
            .font(type_::BODY)
            .color(t.text_secondary)
            .px(16.0)
            .key("retry")
            .on_press(load),
        Status::Ready => col()
            .key("sessions")
            .w_full()
            .grow(1.0)
            .shrink()
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(
                col()
                    .key("rows")
                    .w_full()
                    .growth(GrowthSpec::default())
                    .virtual_rows(
                        s.rows.len(),
                        52.0,
                        |s: &State, i| s.rows[i].id.to_string().into(),
                        session_row,
                    ),
            ),
    };
    col()
        .key("sidebar")
        .w(width)
        .h_full()
        .fill(t.bg)
        .child(header)
        .child(body)
}

fn session_row(s: &State, i: usize) -> El {
    let t = tok::theme(true);
    let session = &s.rows[i];
    let id = session.id;
    let meta = if session.busy {
        Some("working")
    } else if session.unseen {
        Some("new answer")
    } else {
        None
    };
    let row = col()
        .w_full()
        .px(16.0)
        .py(10.0)
        .gap(2.0)
        .hover_fill(t.hover)
        .on_press(move |s: &mut State| {
            s.current = Some(id);
            s.drawer = false;
        })
        .child(
            text(session.title.as_deref().unwrap_or("New session"))
                .font(type_::BODY)
                .color(t.text)
                .max_lines(1),
        )
        .children(meta.map(|meta| text(meta).font(type_::LABEL).color(t.text_secondary)));
    if s.current == Some(id) {
        row.fill(t.hover)
    } else {
        row
    }
}
