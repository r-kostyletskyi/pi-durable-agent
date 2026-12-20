//! The session list: beside the conversation on a wide window, the drawer's content on a narrow one.

use rune::{El, GrowthSpec, ScrollSpec, col, row, text};

use crate::theme::{HEADER, text as type_, text::medium};
use crate::{State, Status, open};

/// Web's sidebar width, `--sidebar-w`'s default.
pub const WIDTH: f32 = 264.0;
/// The drawer leaves a strip of the conversation showing, to tap it closed.
pub const DRAWER_WIDTH: f32 = 300.0;
/// One line of `text-ui` between `py-2` paddings, the height of web's session row.
const ROW: f32 = 37.0;

/// `beside`: the list sits next to the conversation and ends in a rule; as a drawer it has none.
pub fn view(s: &State, lights: f32, width: f32, beside: bool) -> El {
    let t = &s.theme;
    let header = row()
        .w_full()
        .h(HEADER)
        .pl(12.0_f32.max(lights + 8.0))
        .center_y()
        .window_drag()
        .child(text("Sessions").font(medium(type_::UI)).color(t.ink));
    let body = match &s.status {
        Status::Loading => notice(s, "Loading sessions…".to_owned()),
        Status::Failed(error) => notice(s, format!("{error}. Trying again…")),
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
                    .padding(6.0)
                    .growth(GrowthSpec::default())
                    .virtual_rows(
                        s.rows.len(),
                        ROW,
                        |s: &State, i| s.rows[i].id.to_string().into(),
                        session_row,
                    ),
            ),
    };
    // Which of the two servers the lists and the conversation come from.
    let server = s.servers.chosen().map(|url| {
        text(url)
            .font(type_::META)
            .color(t.faint)
            .max_lines(1)
            .w_full()
            .px(12.0)
            .py(8.0)
    });
    col()
        .key("sidebar")
        .w(width)
        .h_full()
        .fill(t.panel)
        .border_sides([0.0, if beside { 1.0 } else { 0.0 }, 0.0, 0.0], t.edge_soft)
        .child(header)
        .child(body)
        .children(server)
}

/// A line in the list's place, which keeps the server line at the bottom.
fn notice(s: &State, message: String) -> El {
    col().w_full().grow(1.0).child(
        text(message)
            .font(type_::UI)
            .color(s.theme.muted)
            .px(12.0)
            .wrap(),
    )
}

fn session_row(s: &State, i: usize) -> El {
    let t = &s.theme;
    let session = &s.rows[i];
    let id = session.id;
    let meta = if session.busy {
        Some("working")
    } else if session.unseen {
        Some("new answer")
    } else {
        None
    };
    let row = row()
        .w_full()
        .px(8.0)
        .py(8.0)
        .gap(8.0)
        .center_y()
        .hover_fill(t.raised.alpha(0.5))
        .on_press(move |s: &mut State| open(s, id))
        .child(
            text(session.title.as_deref().unwrap_or("New session"))
                .font(type_::UI)
                .color(t.ink)
                .max_lines(1)
                .grow(1.0)
                .shrink(),
        )
        .children(meta.map(|meta| text(meta).font(type_::META).color(t.faint)));
    if s.current == Some(id) {
        row.fill(t.raised)
    } else {
        row
    }
}
