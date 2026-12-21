//! The session list: beside the conversation on a wide window, the whole window on a narrow one, and
//! folded to a rail of state marks when the sidebar is collapsed.

use std::rc::Rc;

use rune::{El, GrowthSpec, ScrollSpec, col, row, text};
use rune_kit::ScrollBar;

use super::sessions;
use super::sidebar_header::{self, Place};
use super::sidebar_width;
use crate::State;
use crate::folders::working_counts;
use crate::format::sentence;
use crate::state::Status;
use crate::stream::open;
use crate::theme::text as type_;
use crate::ui::state_mark;

/// One line of `text-ui` between `py-2` paddings, the height of web's session row.
const ROW: f32 = 37.0;

/// The list, `width` points wide (which says whether its heading fits), in `place`; `touch` is a finger.
pub fn view(s: &State, lights: f32, width: f32, place: Place, touch: bool) -> El {
    let t = &s.theme;
    let body = match &s.status {
        Status::Loading => notice(s, "Loading sessions…".to_owned()),
        Status::Failed(error) => notice(s, format!("{}. Trying again…", sentence(error))),
        Status::Ready => sessions::list(s, touch),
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

/// The sidebar folded: the button that opens it, and a mark for each session the list draws, grouped as it groups
/// them (a page of five a folder, none of a folded one) with the headers hidden, as web's rail has them.
pub fn rail(s: &State, lights: f32) -> El {
    let body = match &s.status {
        Status::Ready => {
            let ids: Rc<[u64]> = sessions::rail_rows(s).into();
            let keys = Rc::clone(&ids);
            let working = working_counts(&s.rows);
            let rows = col()
                .key("rail-rows")
                .w_full()
                .grow(1.0)
                .shrink()
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(
                    col()
                        .key("rail-list")
                        .w_full()
                        .padding(6.0)
                        .growth(GrowthSpec::default())
                        .virtual_rows(
                            ids.len(),
                            ROW,
                            move |_: &State, i| format!("rail/{}", keys[i]).into(),
                            move |s: &State, i| {
                                rail_row(s, ids[i], working.get(&ids[i]).copied().unwrap_or(0))
                            },
                        ),
                )
                .scroll_bar(s.theme.kit());
            sessions::cursor::keys(rows)
        }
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
fn rail_row(s: &State, id: u64, working: usize) -> El {
    let Some(session) = s.rows.iter().find(|row| row.id == id) else {
        return row().key(format!("rail/{id}")).h(ROW);
    };
    let row = row()
        .key(format!("rail/{id}"))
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
        .child(state_mark::view_with(&s.theme, session, working));
    if s.current == Some(id) {
        row.fill(s.theme.raised)
    } else {
        row
    }
}
