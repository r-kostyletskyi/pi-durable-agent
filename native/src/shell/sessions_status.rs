//! The state of the app, then how many other sessions work or wait unseen; pressing it lists them (web's
//! `sessions-status/`), as `rune-kit`'s `Menu` where web hand-builds a dropdown.

use rune::{El, col, el, icon, row, text};
use rune_kit::{Menu, MenuItem, Placement};

use crate::folders::{holding_row, sidebar_sessions};
use crate::protocol::SessionSummary;
use crate::stream::{leave, open};
use crate::theme::{SM, Theme, text as type_};
use crate::ui::icons::HOUSE;
use crate::ui::state_mark;
use crate::{State, format};

/// The menu's width, web's `w-80`.
const WIDTH: f32 = 320.0;
/// Web's `size-2`: the square of the state.
const SQUARE: f32 = 8.0;

/// How the app is, as the status bar says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Ok,
    Warn,
    Danger,
}

/// The tone and the word for the state of the app, not of one conversation: the first issue the conversation
/// has, else working, else ready while the session list streams, else offline.
pub fn state_of(connected: bool, busy: bool, issue: Option<&str>) -> (Tone, String) {
    match issue {
        Some(issue) => (Tone::Danger, issue.to_owned()),
        None if busy => (Tone::Warn, "working".to_owned()),
        None if connected => (Tone::Ok, "ready".to_owned()),
        None => (Tone::Danger, "offline".to_owned()),
    }
}

/// The sessions the menu lists besides the open one, as web's `statusRows`.
pub struct Others<'a> {
    /// At work: counted, and listed first.
    pub working: Vec<&'a SessionSummary>,
    /// Idle, with a mark an extension holds on the row: listed, but neither working nor new.
    pub marked: Vec<&'a SessionSummary>,
    /// Finished while nobody looked, and not marked.
    pub unseen: Vec<&'a SessionSummary>,
}

/// What the menu lists besides the open session: sessions at work, those an extension marks, and those that
/// finished while nobody looked. Archived ones and the open one are left out; the rows come newest first.
pub fn others(rows: &[SessionSummary], current: Option<u64>) -> Others<'_> {
    let listed = sidebar_sessions(rows)
        .into_iter()
        .filter(|row| !row.archived && Some(row.id) != current);
    let working = listed.clone().filter(|row| row.busy).collect();
    let marked = listed
        .clone()
        .filter(|row| !row.busy && row.mark.is_some())
        .collect();
    let unseen = listed
        .filter(|row| row.unseen && !row.busy && row.mark.is_none())
        .collect();
    Others {
        working,
        marked,
        unseen,
    }
}

/// The trigger and, in `layer`, the menu it opens.
pub fn view(s: &State, window: f32, layer: &mut Vec<El>) -> El {
    let narrow = window < SM;
    let t = &s.theme;
    let busy = s.conversation.live.busy;
    let (tone, label) = state_of(s.connected, busy, s.composer_error.as_deref());
    // A session started from another has no row: the row that holds it stands in for it.
    let holder = holding_row(s.current, &s.rows);
    let focus = holder.or(s.current);
    let Others {
        working,
        marked,
        unseen,
    } = others(&s.rows, focus);
    // The open session is listed only while it is at work or marked, like the others.
    let active = focus
        .and_then(|id| s.rows.iter().find(|row| row.id == id))
        .filter(|row| row.busy || row.mark.is_some());

    let mark = match tone {
        Tone::Ok => t.ok,
        Tone::Warn => t.warn,
        Tone::Danger => t.danger,
    };
    // A phone has no room for the words after a count.
    let count = |n: usize, word: &str, ink| {
        (n > 0).then(|| {
            let words = if narrow {
                String::new()
            } else {
                format!(" {word}")
            };
            text(format!("· {n}{words}")).font(type_::META).color(ink)
        })
    };
    let trigger = row()
        .key("sessions-status")
        .role("button")
        // No label of its own: what a screen reader hears is its content, "ready · 2 working".
        .help("Sessions at work")
        .px(6.0)
        .py(2.0)
        .gap(6.0)
        .center_y()
        // Web's `-mx-1.5`: the button's padding does not move the state off the bar's edge.
        .mx(-6.0)
        // Web's `aria-expanded:bg-sunken`.
        .fill(if s.shell.working.is_open() {
            t.sunken
        } else {
            rune::Color::TRANSPARENT
        })
        .hover_fill(t.sunken)
        .focusable(true)
        .keyboard_focus_only()
        .press_on_return()
        .child(el().w(SQUARE).h(SQUARE).fill(mark))
        .child(
            text(label)
                .font(type_::META)
                .color(if tone == Tone::Danger {
                    t.danger
                } else {
                    t.ink
                })
                .max_lines(1),
        )
        .children(count(working.len(), "working", t.accent))
        .children(count(unseen.len(), "new", t.ok));

    let mut menu = Menu::new("working-menu")
        .label("Sessions at work")
        .trigger(trigger)
        .open_state(&s.shell.working, |s: &mut State| &mut s.shell.working)
        .placement(Placement::TopStart)
        .gutter(4.0)
        // Web's `w-80 max-w-[calc(100vw-1rem)]`.
        .min_width(WIDTH.min(window - 16.0))
        .max_width(WIDTH.min(window - 16.0))
        .padding(4.0)
        .surface_fill(t.panel)
        .inner_border(1.0)
        .border_color(t.edge_soft)
        .selected_fill(t.raised);
    if let Some(open_row) = active {
        // Pressing the open one only closes the menu.
        menu = menu.custom(item(t, open_row, s.now, holder.is_none()));
    }
    for each in working.iter().chain(&marked).chain(&unseen) {
        menu = menu.custom(item(t, each, s.now, false));
    }
    if active.is_none() && working.is_empty() && marked.is_empty() && unseen.is_empty() {
        menu = menu.custom(
            text("No session is working")
                .font(type_::META)
                .color(t.faint)
                .px(8.0)
                .py(6.0),
        );
    }
    menu = menu.item(
        MenuItem::new("All sessions")
            .key("working/home")
            .lead(icon(&HOUSE, 16.0).color(t.muted))
            .on_select(|s: &mut State| leave(s)),
    );
    menu.build(t.kit(), layer)
}

/// What is read out for an item: the title, the folder and the age, all of which it shows.
fn item_name(session: &SessionSummary, now: f64) -> String {
    let mut parts = vec![
        session.title.as_deref().unwrap_or("New session").to_owned(),
        format::folder_name(session.cwd.as_deref()).to_owned(),
    ];
    parts.extend(session.active_at.map(|at| format::ago(at, now)));
    parts.join(", ")
}

/// One session as web's `SessionRowContent` lays it out: its mark, its title over its folder in mono, and how
/// long ago it was at work, in plain words. The open one is raised and its press only closes the menu.
fn item(t: &Theme, session: &SessionSummary, now: f64, is_open: bool) -> El {
    let id = session.id;
    let entry = row()
        .key(format!("working/{id}"))
        .role("menuitem")
        .label(item_name(session, now))
        .w_full()
        .px(8.0)
        .py(6.0)
        .gap(8.0)
        .center_y()
        .hover_fill(t.raised.alpha(0.5))
        .focusable(true)
        .keyboard_focus_only()
        .press_on_return()
        .on_press(move |s: &mut State| {
            s.shell.working.close();
            if !is_open {
                open(s, id);
            }
        })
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
        .children(
            session
                .active_at
                .map(|at| text(format::ago(at, now)).font(type_::META).color(t.faint)),
        );
    if is_open {
        entry.fill(t.raised).hover_fill(t.raised)
    } else {
        entry
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<SessionSummary> {
        let json = r#"[
            {"id":1,"title":"open","busy":true,"archived":false,"activeAt":9,"unseen":false},
            {"id":2,"title":"b","busy":true,"archived":false,"activeAt":8,"unseen":true},
            {"id":3,"title":"c","busy":false,"archived":false,"activeAt":7,"unseen":true},
            {"id":4,"title":"d","busy":false,"archived":false,"activeAt":6,"unseen":false},
            {"id":5,"title":"e","busy":true,"archived":true,"activeAt":5,"unseen":false}
        ]"#;
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn the_app_is_working_ready_or_offline_and_an_issue_comes_first() {
        let said = |connected, busy, issue| state_of(connected, busy, issue);
        assert_eq!(said(true, false, None), (Tone::Ok, "ready".into()));
        assert_eq!(said(true, true, None), (Tone::Warn, "working".into()));
        assert_eq!(said(false, false, None), (Tone::Danger, "offline".into()));
        // A run that goes on while the list stream is down is still working, as web's.
        assert_eq!(said(false, true, None), (Tone::Warn, "working".into()));
        assert_eq!(
            said(true, true, Some("the server did not answer")),
            (Tone::Danger, "the server did not answer".into())
        );
    }

    #[test]
    fn the_menu_lists_working_sessions_then_unseen_ones_without_the_open_or_archived() {
        let rows = rows();
        let ids = |list: Vec<&SessionSummary>| list.iter().map(|row| row.id).collect::<Vec<_>>();
        let found = others(&rows, Some(1));
        assert_eq!(ids(found.working), [2]);
        // A session at work that also has an unseen answer is counted once, as working.
        assert_eq!(ids(found.unseen), [3]);
        let found = others(&rows, None);
        assert_eq!(ids(found.working), [1, 2]);
        assert_eq!(ids(found.unseen), [3]);
        assert!(found.marked.is_empty());
    }

    #[test]
    fn an_idle_session_an_extension_marks_is_listed_but_is_not_counted_as_new() {
        let json = r#"[
            {"id":1,"title":"a","busy":false,"archived":false,"activeAt":9,"unseen":true,"mark":"waiting"},
            {"id":2,"title":"b","busy":false,"archived":false,"activeAt":8,"unseen":true},
            {"id":3,"title":"c","busy":true,"archived":false,"activeAt":7,"unseen":false,"mark":"x"},
            {"id":4,"title":"d","busy":false,"archived":false,"activeAt":6,"unseen":false,"mark":"y"}
        ]"#;
        let rows: Vec<SessionSummary> = serde_json::from_str(json).unwrap();
        let ids = |list: Vec<&SessionSummary>| list.iter().map(|row| row.id).collect::<Vec<_>>();
        let found = others(&rows, None);
        assert_eq!(ids(found.unseen), [2], "the marked rows are not new");
        assert_eq!(ids(found.marked), [1, 4]);
        assert_eq!(
            ids(found.working),
            [3],
            "a mark does not make a session idle"
        );
    }
}
