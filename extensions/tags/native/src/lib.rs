//! The native half of `web.tsx` and `details.tsx`: a session row's first tag and `+N`, the Tags submenu of a
//! session's menu, the list's tag filter, and the Extensions dialog's page that makes, renames, recolours and drops
//! tags.
//!
//! The server is asked in order, one request at a time, on a thread of its own: each answer is the whole state after
//! every request before it, so the last answer is always the one to show, and no change waits behind a newer one.

mod details;

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};

use pi_durable_agent_native_sdk::icon_button::{self, ICON_SM};
use pi_durable_agent_native_sdk::rune::{Color, El, Icon, el, icon, row, text};
use pi_durable_agent_native_sdk::rune_kit::{Menu, MenuEntry, MenuItem, MenuState, Placement};
use pi_durable_agent_native_sdk::serde_json::{self, Value, json};
use pi_durable_agent_native_sdk::theme::{Theme, text as type_};
use pi_durable_agent_native_sdk::{
    Actions, Half, Host, SessionFilter, SessionMenuItem, SessionRow, SessionRowItem,
};
use serde::Deserialize;

const FOLDER: &str = "tags";
/// Web's `max-w-20`: a row also has a title and a time to hold.
const CHIP: f32 = 80.0;
/// Web's `w-56`.
const MENU: f32 = 224.0;
/// `refs.ts`'s `TAG_COLORS`, each a `tag-*` role.
const COLORS: [&str; 8] = [
    "red", "peach", "yellow", "green", "teal", "blue", "mauve", "pink",
];

// Lucide's icons, as `lucide-react` 1.88.0 ships them (ISC, `LICENSE.lucide`).
static TAG: Icon = Icon {
    name: "lucide-tag",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M12.586 2.586A2 2 0 0 0 11.172 2H4a2 2 0 0 0-2 2v7.172a2 2 0 0 0 .586 1.414l8.704 8.704a2.426 2.426 0 0 0 3.42 0l6.58-6.58a2.426 2.426 0 0 0 0-3.42z"/><circle cx="7.5" cy="7.5" r=".5" fill="currentColor"/></g>"#,
};
static LIST_FILTER: Icon = Icon {
    name: "lucide-list-filter",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M2 5h20"/><path d="M6 12h12"/><path d="M9 19h6"/></g>"#,
};
static X: Icon = Icon {
    name: "lucide-x",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></g>"#,
};

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
struct Tag {
    id: String,
    name: String,
    color: String,
}

/// `refs.ts`'s `TagsState`: every tag, and the tags each session carries, keyed by session id as a string.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
struct TagsState {
    tags: Vec<Tag>,
    sessions: HashMap<String, Vec<String>>,
}

impl TagsState {
    fn held(&self, session: u64) -> &[String] {
        self.sessions
            .get(&session.to_string())
            .map_or(&[], Vec::as_slice)
    }

    /// The session's tags, in the tags' order.
    fn tags_of(&self, session: u64) -> Vec<&Tag> {
        let held = self.held(session);
        self.tags
            .iter()
            .filter(|tag| held.contains(&tag.id))
            .collect()
    }
}

/// One request to the server, in the queue.
struct Job {
    actions: Actions,
    name: &'static str,
    session: Option<u64>,
    args: Value,
}

struct Answer {
    name: &'static str,
    result: Result<TagsState, String>,
}

#[derive(Default)]
struct Tags {
    /// The tags as the server last said them; `None` until the first answer.
    state: Option<TagsState>,
    /// Moves with every answer shown: what the rows' marks read.
    version: u64,
    jobs: Option<Sender<Job>>,
    answers: Option<Receiver<Answer>>,
    /// Changes sent and not answered yet: the page's buttons wait for them.
    changes: usize,
    started: bool,
    focused: bool,
    showing: bool,
    /// What the page says went wrong, as web's details page does.
    error: Option<String>,
    /// The filter's chosen tags, on this device only, as web's.
    chosen: Vec<String>,
    filter: MenuState,
    form: details::Form,
}

fn hue(t: &Theme, color: &str) -> Color {
    match color {
        "red" => t.tag_red,
        "peach" => t.tag_peach,
        "yellow" => t.tag_yellow,
        "green" => t.tag_green,
        "teal" => t.tag_teal,
        "blue" => t.tag_blue,
        "pink" => t.tag_pink,
        // `refs.ts`'s `FALLBACK_COLOR`.
        _ => t.tag_mauve,
    }
}

/// The hue itself, web's `size-2` dot in a menu.
fn dot(t: &Theme, color: &str) -> El {
    el().w(8.0).h(8.0).fill(hue(t, color))
}

/// Queues `name` behind every request already sent; the thread is made by the first one.
fn send<S: Host>(s: &mut S, name: &'static str, session: Option<u64>, args: Value) {
    let (actions, waker) = (s.actions(), s.waker());
    let held = s.store_mut().get_mut::<Tags>();
    if held.jobs.is_none() {
        let (jobs, inbox) = channel::<Job>();
        let (outbox, answers) = channel();
        std::thread::spawn(move || {
            for job in inbox {
                let result = job
                    .actions
                    .call(FOLDER, job.name, job.session, &job.args)
                    .and_then(|answer| {
                        serde_json::from_value(answer).map_err(|_| "Invalid tags".to_owned())
                    });
                if outbox
                    .send(Answer {
                        name: job.name,
                        result,
                    })
                    .is_err()
                {
                    break;
                }
                if let Some(wake) = &waker {
                    wake();
                }
            }
        });
        held.jobs = Some(jobs);
        held.answers = Some(answers);
    }
    if name != "state" {
        held.changes += 1;
    }
    if let Some(jobs) = &held.jobs {
        // The thread only stops once `Tags` is gone, and with it this sender.
        let _ = jobs.send(Job {
            actions,
            name,
            session,
            args,
        });
    }
}

fn poll<S: Host>(s: &mut S, tx: &mut pi_durable_agent_native_sdk::rune::Tx) -> bool {
    let (focused, showing) = (s.window_focused(), s.details_open() == Some(FOLDER));
    let held = s.store_mut().get_mut::<Tags>();
    // Read at start, and again when the window comes back or the page opens: that is how another device's change
    // arrives, as web reads again when its page is shown.
    let read = !held.started || (focused && !held.focused) || (showing && !held.showing);
    (held.started, held.focused, held.showing) = (true, focused, showing);
    if read {
        send(s, "state", None, Value::Null);
    }
    let answers: Vec<Answer> = s
        .store()
        .get::<Tags>()
        .and_then(|held| held.answers.as_ref())
        .map(|answers| answers.try_iter().collect())
        .unwrap_or_default();
    let changed = !answers.is_empty();
    for Answer { name, result } in answers {
        let held = s.store_mut().get_mut::<Tags>();
        let change = name != "state";
        if change {
            held.changes = held.changes.saturating_sub(1);
        }
        match result {
            Ok(state) => {
                held.state = Some(state);
                held.version += 1;
                if change {
                    held.error = None;
                    details::landed(held, name);
                }
            }
            // A row has nothing to say about a failed read; the page says it.
            Err(error) if !change => held.error = Some(error),
            Err(error) => {
                if showing {
                    held.error = Some(error);
                } else {
                    s.notify(tx, error);
                }
                // A change that failed may still have landed in part: read the file instead of keeping a guess.
                send(s, "state", None, Value::Null);
            }
        }
    }
    changed
}

fn state<S: Host>(s: &S) -> Option<&TagsState> {
    s.store().get::<Tags>()?.state.as_ref()
}

/// The first tag in its hue, then how many more: web's `SessionTags`.
fn mark<S: Host>(s: &S, session: &SessionRow<'_>) -> Option<El> {
    let tags = state(s)?.tags_of(session.id);
    let (first, rest) = tags.split_first()?;
    let t = s.theme();
    let more = (!rest.is_empty()).then(|| {
        let names: Vec<&str> = rest.iter().map(|tag| tag.name.as_str()).collect();
        text(format!("+{}", rest.len()))
            .font(type_::META)
            .color(t.faint)
            .help(names.join(", "))
    });
    Some(
        row()
            .min_w(0.0)
            .shrink()
            .gap(4.0)
            .center_y()
            .child(
                text(first.name.clone())
                    .font(type_::META)
                    .color(hue(t, &first.color))
                    .max_lines(1)
                    .max_w(CHIP)
                    .min_w(0.0)
                    .shrink()
                    .help(first.name.clone()),
            )
            .children(more),
    )
}

fn version<S: Host>(s: &S) -> u64 {
    s.store().get::<Tags>().map_or(0, |held| held.version)
}

/// A checkbox per tag that stays open, so several go on at once: web's `TagsMenu`.
fn submenu<S: Host>(s: &S, session: u64) -> Vec<MenuEntry> {
    let t = s.theme();
    let Some(state) = state(s).filter(|state| !state.tags.is_empty()) else {
        return vec![MenuEntry::item(
            MenuItem::new("No tags yet. Add them in Extensions.")
                .key(format!("tags/{session}/none"))
                .aria_disabled(true),
        )];
    };
    let held = state.held(session);
    state
        .tags
        .iter()
        .map(|tag| {
            let id = tag.id.clone();
            MenuEntry::item(
                MenuItem::new(tag.name.clone())
                    .key(format!("tags/{session}/{}", tag.id))
                    .lead(dot(t, &tag.color))
                    .checked(held.contains(&tag.id))
                    .close_on_select(false)
                    .on_select(move |s: &mut S| {
                        send(s, "toggle", Some(session), json!({ "tag": id }));
                    }),
            )
        })
        .collect()
}

/// The chosen tags that still exist: one dropped in the settings stops filtering.
fn live<'a>(state: &TagsState, chosen: &'a [String]) -> Vec<&'a String> {
    chosen
        .iter()
        .filter(|id| state.tags.iter().any(|tag| &tag.id == *id))
        .collect()
}

/// Every session that carries at least one chosen tag; `None` while none is chosen.
fn kept_by(state: &TagsState, chosen: &[String]) -> Option<Vec<u64>> {
    let live = live(state, chosen);
    (!live.is_empty()).then(|| {
        state
            .sessions
            .iter()
            .filter(|(_, held)| held.iter().any(|id| live.contains(&id)))
            .filter_map(|(session, _)| session.parse().ok())
            .collect()
    })
}

fn kept<S: Host>(s: &S) -> Option<Vec<u64>> {
    let held = s.store().get::<Tags>()?;
    kept_by(held.state.as_ref()?, &held.chosen)
}

/// The filter's button and its checklist, drawn only when tags exist: web's `TagFilter`. One `Menu` makes both the
/// button in the list's header and the checklist at the window's root.
fn filter_menu<S: Host>(s: &S) -> Option<Menu> {
    let held = s.store().get::<Tags>()?;
    let state = held.state.as_ref().filter(|state| !state.tags.is_empty())?;
    let live = live(state, &held.chosen);
    let t = s.theme();
    let label = if live.is_empty() {
        "Filter by tag".to_owned()
    } else {
        format!("Filtered by {} tags", live.len())
    };
    let count = (!live.is_empty()).then(|| {
        // Web's count over the button's top right corner, `size-3.5` in the accent.
        row()
            .a11y_hidden()
            .pin(None, Some(-2.0), Some(-2.0), None)
            .w(14.0)
            .h(14.0)
            .justify_center()
            .center_y()
            .fill(t.accent)
            .child(
                text(live.len().to_string())
                    .font(type_::META)
                    .color(t.on_accent),
            )
    });
    let trigger = icon_button::view(
        t,
        "tags-filter",
        &label,
        &LIST_FILTER,
        ICON_SM,
        Some(!live.is_empty()),
    )
    .children(count);
    let mut menu = Menu::new("tags-filter-menu")
        .label("Filter by tag")
        .trigger(trigger)
        .open_state(&held.filter, |s: &mut S| {
            &mut s.store_mut().get_mut::<Tags>().filter
        })
        .placement(Placement::BottomEnd)
        .min_width(MENU)
        .max_width(MENU);
    for tag in &state.tags {
        let id = tag.id.clone();
        menu = menu.item(
            MenuItem::new(tag.name.clone())
                .key(format!("tags-filter/{}", tag.id))
                .lead(dot(t, &tag.color))
                .checked(live.contains(&&tag.id))
                // Stay open: choosing two tags should not mean opening the menu twice.
                .close_on_select(false)
                .on_select(move |s: &mut S| {
                    let chosen = &mut s.store_mut().get_mut::<Tags>().chosen;
                    if let Some(at) = chosen.iter().position(|each| *each == id) {
                        chosen.remove(at);
                    } else {
                        chosen.push(id.clone());
                    }
                }),
        );
    }
    if !live.is_empty() {
        menu = menu.separator().item(
            MenuItem::new("Show every tag")
                .key("tags-filter/all")
                .lead(icon(&X, 16.0).color(t.muted))
                .on_select(|s: &mut S| s.store_mut().get_mut::<Tags>().chosen.clear()),
        );
    }
    Some(menu)
}

fn filter<S: Host>(s: &S) -> Option<El> {
    Some(filter_menu(s)?.build_trigger(s.theme().kit()))
}

fn filter_overlay<S: Host>(s: &S, layer: &mut Vec<El>) {
    if let Some(menu) = filter_menu(s) {
        menu.build_overlay(s.theme().kit(), layer);
    }
}

pub fn half<S: Host>() -> Half<S> {
    Half {
        session_row: vec![SessionRowItem {
            id: "tags",
            view: mark::<S>,
            version: version::<S>,
        }],
        session_filter: vec![SessionFilter {
            id: "tags",
            view: filter::<S>,
            overlay: filter_overlay::<S>,
            kept: kept::<S>,
        }],
        session_menu: vec![SessionMenuItem {
            id: "tags",
            label: |_| "Tags".to_owned(),
            icon: |_| &TAG,
            // The submenu is the item: there is nothing to run.
            run: |_, _, _| {},
            submenu: Some(submenu::<S>),
        }],
        details: Some(details::view::<S>),
        poll: Some(poll::<S>),
        ..Half::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> TagsState {
        serde_json::from_value(json!({
            "tags": [
                { "id": "a", "name": "Bug", "color": "red" },
                { "id": "b", "name": "Docs", "color": "blue" },
            ],
            "sessions": { "1": ["b", "a"], "2": ["b"], "3": ["gone"] },
        }))
        .unwrap()
    }

    #[test]
    fn a_session_shows_its_tags_in_the_tags_order() {
        let sample = state();
        let names: Vec<&str> = sample
            .tags_of(1)
            .iter()
            .map(|tag| tag.name.as_str())
            .collect();
        assert_eq!(names, ["Bug", "Docs"]);
        assert!(state().tags_of(9).is_empty());
    }

    #[test]
    fn the_filter_keeps_sessions_with_any_chosen_tag_and_ignores_a_dropped_one() {
        let sorted = |ids: Option<Vec<u64>>| {
            ids.map(|mut ids| {
                ids.sort_unstable();
                ids
            })
        };
        let chosen = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
        assert_eq!(kept_by(&state(), &[]), None);
        assert_eq!(sorted(kept_by(&state(), &chosen(&["a"]))), Some(vec![1]));
        assert_eq!(
            sorted(kept_by(&state(), &chosen(&["a", "b"]))),
            Some(vec![1, 2])
        );
        assert_eq!(
            kept_by(&state(), &chosen(&["gone"])),
            None,
            "a tag that is not there filters nothing"
        );
    }
}
