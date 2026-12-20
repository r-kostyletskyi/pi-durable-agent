//! The conversation's place: its header, its transcript and the composer under it.

use rune::tok::{self, type_};
use rune::{El, col, row, text};

use super::BAR;
use crate::{State, composer, transcript};

/// `narrow`: the session list is a drawer, opened from this header.
pub fn view(s: &State, narrow: bool, lights: f32) -> El {
    let t = tok::theme(true);
    let open = s
        .current
        .and_then(|id| s.rows.iter().find(|row| row.id == id));
    let title = match open {
        Some(session) => session.title.as_deref().unwrap_or("New session"),
        None => "Pi",
    };
    let sessions = narrow.then(|| {
        text("Sessions")
            .key("open-drawer")
            .role("button")
            .label("Sessions")
            .font(type_::LABEL)
            .color(t.text)
            .px(10.0)
            .py(6.0)
            .radius(8.0)
            .fill(t.control_off)
            .on_press(|s: &mut State| s.drawer = true)
    });
    let header = row()
        .w_full()
        .h(BAR)
        .pl(16.0_f32.max(lights + 8.0))
        .pr(16.0)
        .gap(12.0)
        .center_y()
        .window_drag()
        .children(sessions)
        .child(
            text(title)
                .font(type_::TITLE)
                .color(t.text)
                .max_lines(1)
                .shrink(),
        );
    let body = match open {
        Some(_) => transcript::view(&s.conversation),
        None => col().w_full().grow(1.0).center().child(
            text("Pick a session.")
                .font(type_::BODY)
                .color(t.text_secondary),
        ),
    };
    col()
        .key("conversation")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h_full()
        .child(header)
        .child(body)
        .children(open.map(|_| composer::view(s)))
}
