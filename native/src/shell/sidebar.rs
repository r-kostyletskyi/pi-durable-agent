//! The session list: beside the conversation on a wide window, the whole window on a narrow one, and
//! folded to a rail of state marks when the sidebar is collapsed.

use rune::{El, GrowthSpec, ScrollSpec, col, row, text};

use super::sidebar_header::{self, Place};
use super::sidebar_width;
use crate::State;
use crate::state::Status;
use crate::stream::open;
use crate::theme::text as type_;
use crate::ui::state_mark;

/// One line of `text-ui` between `py-2` paddings, the height of web's session row.
const ROW: f32 = 37.0;

/// The list, `width` points wide (which says whether its heading fits), in `place`.
pub fn view(s: &State, lights: f32, width: f32, place: Place) -> El {
    let t = &s.theme;
    let body = match &s.status {
        Status::Loading => notice(s, "Loading sessions…".to_owned()),
        Status::Failed(error) => notice(s, format!("{error}. Trying again…")),
        Status::Ready => rows(s, session_row),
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
        .w_full()
        .h_full()
        .fill(t.panel)
        .child(sidebar_header::view(s, lights, width, place))
        .child(body)
        .children(server)
}

/// The sidebar folded: the button that opens it, and a mark for each session.
pub fn rail(s: &State, lights: f32) -> El {
    let body = match &s.status {
        Status::Ready => rows(s, rail_row),
        Status::Loading | Status::Failed(_) => col().w_full().grow(1.0),
    };
    col()
        .key("sidebar")
        .w(sidebar_width::RAIL)
        .h_full()
        .fill(s.theme.panel)
        .border_sides([0.0, 1.0, 0.0, 0.0], s.theme.edge_soft)
        .child(sidebar_header::rail(s, lights))
        .child(body)
}

/// The scrolling list of one row per session, built only for the rows on screen.
fn rows(s: &State, build: fn(&State, usize) -> El) -> El {
    col()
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
                    build,
                ),
        )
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

/// A session in the rail: its mark alone, the title on hover.
fn rail_row(s: &State, i: usize) -> El {
    let session = &s.rows[i];
    let id = session.id;
    let row = row()
        .w_full()
        .h(ROW)
        .justify_center()
        .center_y()
        .help(session.title.as_deref().unwrap_or("New session").to_owned())
        .hover_fill(s.theme.raised.alpha(0.5))
        .focusable(true)
        .keyboard_focus_only()
        .press_on_return()
        .on_press(move |s: &mut State| open(s, id))
        .child(state_mark::view(&s.theme, session));
    if s.current == Some(id) {
        row.fill(s.theme.raised)
    } else {
        row
    }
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
        .focusable(true)
        .keyboard_focus_only()
        .press_on_return()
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
