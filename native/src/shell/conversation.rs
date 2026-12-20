//! The conversation's place: its header, its transcript and the composer under it.

use rune::{Cx, El, col, row, text};

use crate::theme::{HEADER, text as type_, text::medium};
use crate::{State, composer, transcript};

/// `narrow`: the session list is a drawer, opened from this header.
pub fn view(s: &State, cx: &mut Cx<State>, narrow: bool, lights: f32) -> El {
    let t = &s.theme;
    let open = s
        .current
        .and_then(|id| s.rows.iter().find(|row| row.id == id));
    let title = match open {
        Some(session) => session.title.as_deref().unwrap_or("New session"),
        None => "Pi",
    };
    // Web's ghost button: muted text, raised under the pointer.
    let sessions = narrow.then(|| {
        text("Sessions")
            .key("open-drawer")
            .role("button")
            .label("Sessions")
            .font(type_::UI)
            .color(t.muted)
            .px(12.0)
            .py(4.0)
            .hover_fill(t.raised)
            .on_press(|s: &mut State| s.drawer = true)
    });
    let header = row()
        .w_full()
        .h(HEADER)
        .pl(12.0_f32.max(lights + 8.0))
        .pr(12.0)
        .gap(8.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.edge_soft)
        .window_drag()
        .children(sessions)
        .child(
            text(title)
                .font(medium(type_::INTERFACE))
                .color(t.ink)
                .max_lines(1)
                .shrink(),
        );
    let body = match open {
        Some(_) => transcript::view(s),
        None => col().w_full().grow(1.0).center().child(
            text("Pick a session.")
                .font(type_::INTERFACE)
                .color(t.muted),
        ),
    };
    col()
        .key("conversation")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h_full()
        .fill(t.canvas)
        .child(header)
        .child(body)
        .children(open.map(|session| composer::view(s, cx, session.id)))
}
