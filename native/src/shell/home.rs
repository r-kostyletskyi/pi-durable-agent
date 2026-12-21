//! The home page, when no session is open (web's `home.tsx`): every session in one list, grouped as what is
//! working, what finished unseen, and the 20 most recent; the rest of the history is the sidebar's.

use rune::{El, ScrollSpec, col, el, icon, row, text};

use super::conversation::sessions_button;
use super::folder_picker;
use crate::State;
use crate::folders::sidebar_sessions;
use crate::format::{self, sentence};
use crate::protocol::SessionSummary;
use crate::state::Status;
use crate::stream::open;
use crate::theme::{Theme, text as type_, text::medium};
use crate::ui::icons::PLUS;
use crate::ui::state_mark;

/// Web's `RECENT`.
const RECENT: usize = 20;
/// Web's `lg:max-w-3xl`: from `lg` up the list is a column this wide, centred.
const COLUMN: f32 = 768.0;

/// One group of the page: the sessions it lists under a heading.
struct Group<'a> {
    name: &'static str,
    rows: Vec<&'a SessionSummary>,
}

/// Web's groups, from the rows as the sidebar lists them (the ones it has a row for, newest first, archived left
/// out). A session that works and has an unseen answer is in both of the first two.
fn groups(all: &[SessionSummary]) -> Vec<Group<'_>> {
    let rows: Vec<&SessionSummary> = sidebar_sessions(all)
        .into_iter()
        .filter(|row| !row.archived)
        .collect();
    let of = |keep: &dyn Fn(&SessionSummary) -> bool| {
        rows.iter().copied().filter(|row| keep(row)).collect()
    };
    vec![
        Group {
            name: "Working",
            rows: of(&|row| row.busy),
        },
        Group {
            name: "Not viewed",
            rows: of(&|row| row.unseen),
        },
        Group {
            name: "Recent",
            rows: rows
                .iter()
                .copied()
                .filter(|row| !row.busy && !row.unseen)
                .take(RECENT)
                .collect(),
        },
    ]
}

/// `narrow` is a window under `lg`, where the page has the button for the session list, and `lights` what the
/// window's own buttons take at its leading edge.
pub fn view(s: &State, narrow: bool, lights: f32) -> El {
    let t = &s.theme;
    let listed = groups(&s.rows);
    let new = row()
        .key("home-new")
        .role("button")
        .label("New session")
        .px(8.0)
        .py(4.0)
        .gap(6.0)
        .center_y()
        .hover_fill(t.raised)
        .focusable(true)
        .keyboard_focus_only()
        .press_on_return()
        .on_press(|s: &mut State| folder_picker::open(s))
        .child(icon(&PLUS, 14.0).color(t.muted))
        .child(text("New session").font(type_::META).color(t.muted));
    let header = row()
        .key("home-header")
        .w_full()
        .pl(12.0_f32.max(lights + 8.0))
        .pr(12.0)
        .py(10.0)
        .gap(12.0)
        .center_y()
        .border_layout()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.edge_soft)
        .window_drag()
        .child(
            row()
                .gap(8.0)
                .min_w(0.0)
                .shrink()
                .center_y()
                .children(narrow.then(|| sessions_button(s)))
                .child(
                    text("Home")
                        .font(medium(type_::INTERFACE))
                        .color(t.ink)
                        .max_lines(1),
                ),
        )
        .child(el().grow(1.0))
        .child(new);
    // A list that has not come says why, in web's words for an unreachable server, rather than that there are none.
    let empty = s.rows.is_empty().then(|| {
        let (words, ink) = match &s.status {
            Status::Failed(error) => (format!("{}. Trying again…", sentence(error)), t.danger),
            Status::Loading => ("Loading sessions…".to_owned(), t.faint),
            Status::Ready => ("No sessions yet".to_owned(), t.faint),
        };
        text(words).font(type_::META).color(ink).px(8.0)
    });
    let page = col()
        .key("home-groups")
        .w_full()
        .gap(16.0)
        .children(empty)
        .children(
            listed
                .iter()
                .filter(|group| !group.rows.is_empty())
                .map(|group| group_view(s, group)),
        )
        .children(crate::extensions::home(s));
    col()
        .key("home")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h_full()
        .fill(t.canvas)
        .child(header)
        .child(
            col()
                .key("home-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(
                    col()
                        .w_full()
                        .items_center()
                        .px(12.0)
                        .py(16.0)
                        .child(if narrow { page } else { page.max_w(COLUMN) }),
                ),
        )
}

fn group_view(s: &State, group: &Group<'_>) -> El {
    let t = &s.theme;
    col()
        .key(format!("home/{}", group.name))
        .w_full()
        .child(
            // Indented past the state mark a row keeps before its title, so a heading starts over the titles.
            text(format!("{} {}", group.name, group.rows.len()))
                .font(type_::META)
                .color(t.faint)
                .py(6.0)
                .pr(8.0)
                .pl(24.0),
        )
        .children(
            group
                .rows
                .iter()
                .map(|session| session_row(s, group.name, session)),
        )
}

/// A row of a list across folders: mark, title over folder, and time (web's `SessionRowContent`).
fn session_row(s: &State, group: &str, session: &SessionSummary) -> El {
    let t: &Theme = &s.theme;
    let id = session.id;
    let mut entry = row()
        .key(format!("home/{group}/{id}"))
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
        .child(state_mark::view(t, session))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(
                    text(session.title.as_deref().unwrap_or("New session"))
                        .font(type_::UI)
                        .color(t.ink)
                        .max_lines(1),
                )
                .child(
                    text(format::folder_name(session.cwd.as_deref()))
                        .font(type_::CODE)
                        .color(t.faint)
                        .max_lines(1),
                ),
        )
        .child(
            row()
                .min_w(28.0)
                .justify_end()
                .children(session.active_at.map(|at| {
                    text(format::ago(at, s.now))
                        .font(type_::META)
                        .color(t.faint)
                })),
        );
    if let Some(cwd) = &session.cwd {
        entry = entry.help(cwd.clone());
    }
    entry
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: u64, busy: bool, unseen: bool) -> SessionSummary {
        serde_json::from_value(serde_json::json!({
            "id": id, "title": null, "busy": busy, "archived": false, "activeAt": null, "unseen": unseen
        }))
        .unwrap()
    }

    #[test]
    fn the_groups_are_working_not_viewed_and_the_twenty_most_recent_of_the_rest() {
        let mut rows = vec![row(1, true, false), row(2, true, true), row(3, false, true)];
        rows.extend((10..40).map(|id| row(id, false, false)));
        let listed = groups(&rows);
        let ids = |group: &Group<'_>| group.rows.iter().map(|row| row.id).collect::<Vec<_>>();
        assert_eq!(ids(&listed[0]), [1, 2]);
        // A session at work with an answer nobody saw is in both, as web's.
        assert_eq!(ids(&listed[1]), [2, 3]);
        assert_eq!(ids(&listed[2]), (10..30).collect::<Vec<_>>());
        assert_eq!(
            listed.iter().map(|group| group.name).collect::<Vec<_>>(),
            ["Working", "Not viewed", "Recent"]
        );
    }
}
