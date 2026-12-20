//! The native half of `web.tsx`: the open session's branch beside its title, and a popover to search the
//! branches, switch to one or create one. Not while the agent runs: its files would change under it.

use pi_durable_agent_native_sdk::rune::{
    El, Icon, Latest, ScrollSpec, TextEdit, Tx, col, icon, row, text, text_input,
};
use pi_durable_agent_native_sdk::rune_kit::{Placement, Popover};
use pi_durable_agent_native_sdk::serde_json::{self, Value, json};
use pi_durable_agent_native_sdk::theme::{Theme, text as type_};
use pi_durable_agent_native_sdk::{Actions, Half, Host, StatusItem};
use serde::Deserialize;

/// Lucide's `git-branch`, `folder-git-2`, `check` and `plus`, as `lucide-react` 1.88.0 ships them (ISC,
/// `LICENSE.lucide`).
static GIT_BRANCH: Icon = Icon {
    name: "lucide-git-branch",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M15 6a9 9 0 0 0-9 9V3"/><circle cx="18" cy="6" r="3"/><circle cx="6" cy="18" r="3"/></g>"#,
};
static FOLDER_GIT: Icon = Icon {
    name: "lucide-folder-git-2",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M18 19a5 5 0 0 1-5-5v8"/><path d="M9 20H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H20a2 2 0 0 1 2 2v5"/><circle cx="13" cy="12" r="2"/><circle cx="20" cy="19" r="2"/></g>"#,
};
static CHECK: Icon = Icon {
    name: "lucide-check",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M20 6 9 17l-5-5"/></g>"#,
};
static PLUS: Icon = Icon {
    name: "lucide-plus",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M5 12h14"/><path d="M12 5v14"/></g>"#,
};

/// Web's `w-96`.
const WIDTH: f32 = 384.0;
/// Web's `max-h-72`.
const LIST: f32 = 288.0;
const ROW: f32 = 32.0;

#[derive(Clone, Debug, Deserialize)]
struct Choice {
    name: String,
    worktree: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
struct Moved {
    branch: String,
    worktree: Option<String>,
}

/// What the branch was read for: a new folder, a run ending, and a change its own commits do not show can each
/// change it.
type Reading = (u64, Option<String>, bool, u64);

#[derive(Default)]
struct GitBranch {
    read_for: Option<Reading>,
    /// The open session's branch; `None` outside a repository, and while it is read.
    current: Option<String>,
    reads: Latest<(u64, Option<String>)>,
    open: bool,
    names: Vec<Choice>,
    /// False while the list loads, and after it could not be read: there is nothing to create against.
    listed: bool,
    lists: Latest<(u64, Result<Vec<Choice>, String>)>,
    query: TextEdit,
    pending: bool,
    /// A switch or a creation: the session, and the branch it moved to.
    moves: Latest<(u64, Result<Moved, String>)>,
}

fn call<T: for<'de> Deserialize<'de>>(
    actions: &Actions,
    name: &str,
    session: u64,
    args: &Value,
) -> Result<T, String> {
    let answer = actions.call("git-branch", name, Some(session), args)?;
    serde_json::from_value(answer).map_err(|_| format!("the {name} answer is malformed"))
}

fn poll<S: Host>(s: &mut S, tx: &mut Tx) -> bool {
    let reading = s
        .session()
        .map(|id| (id, s.cwd().map(str::to_owned), s.busy(), s.revision()));
    let (actions, waker) = (s.actions(), s.waker());
    let held = s.store_mut().get_mut::<GitBranch>();
    if let Some(waker) = waker {
        held.reads.set_waker(waker.clone());
        held.lists.set_waker(waker.clone());
        held.moves.set_waker(waker);
    }
    let mut changed = false;
    if held.read_for != reading {
        // Another session starts from nothing, as web's item keyed by the session does.
        if held.read_for.as_ref().map(|r| r.0) != reading.as_ref().map(|r| r.0) {
            held.current = None;
            held.open = false;
            held.names.clear();
            held.listed = false;
            held.query = TextEdit::default();
            held.pending = false;
            changed = true;
        }
        held.read_for = reading.clone();
        if let Some((id, ..)) = reading {
            held.reads.request(actions, move |actions| {
                // `null` outside a repository, else `{ branch }`.
                let found = actions
                    .call("git-branch", "branch", Some(id), &Value::Null)
                    .ok()
                    .and_then(|answer| Some(answer.get("branch")?.as_str()?.to_owned()));
                (id, found)
            });
        }
    }
    let open = held.read_for.as_ref().map(|r| r.0);
    if let Some((id, found)) = held.reads.take()
        && Some(id) == open
    {
        held.current = found;
        changed = true;
    }
    if let Some((id, answer)) = held.lists.take()
        && Some(id) == open
    {
        match answer {
            Ok(names) => {
                held.names = names;
                held.listed = true;
            }
            Err(error) => {
                held.names.clear();
                s.notify(tx, error);
            }
        }
        changed = true;
    }
    let held = s.store_mut().get_mut::<GitBranch>();
    if let Some((id, answer)) = held.moves.take()
        && Some(id) == open
    {
        held.pending = false;
        match answer {
            Ok(moved) => {
                held.current = Some(moved.branch.clone());
                held.open = false;
                // The agent still has the old folder in its head; the draft tells it, and the person sends it.
                if let Some(worktree) = moved.worktree {
                    s.append_draft(
                        id,
                        &format!("Worktree changed to {worktree} (branch {}).", moved.branch),
                    );
                }
            }
            Err(error) => s.notify(tx, error),
        }
        changed = true;
    }
    changed
}

fn toggle<S: Host>(s: &mut S, _: &mut Tx) {
    if s.busy() {
        return;
    }
    let Some(id) = s.session() else {
        return;
    };
    let actions = s.actions();
    let held = s.store_mut().get_mut::<GitBranch>();
    held.open = !held.open;
    if held.open {
        held.query = TextEdit::default();
        held.listed = false;
        held.lists.request(actions, move |actions| {
            (id, call(&actions, "branches", id, &Value::Null))
        });
    }
}

/// Switches to `name` (`create` false) or creates it.
fn go<S: Host>(s: &mut S, name: String, create: bool) {
    let Some(id) = s.session() else {
        return;
    };
    let actions = s.actions();
    let held = s.store_mut().get_mut::<GitBranch>();
    if held.pending {
        return;
    }
    held.pending = true;
    held.moves.request(actions, move |actions| {
        let args = json!({ "branch": name });
        let moved = if create {
            call::<Value>(&actions, "create", id, &args).and_then(|value| {
                value
                    .get("branch")
                    .and_then(Value::as_str)
                    .map(|branch| Moved {
                        branch: branch.to_owned(),
                        worktree: None,
                    })
                    .ok_or_else(|| "the create answer is malformed".to_owned())
            })
        } else {
            call(&actions, "checkout", id, &args)
        };
        (id, moved)
    });
}

fn choice_row<S: Host>(t: &Theme, choice: &Choice, current: &str) -> El {
    let name = choice.name.clone();
    row()
        .key(format!("branch/{}", choice.name))
        .w_full()
        .h(ROW)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .role("option")
        .label(choice.name.clone())
        .hover_fill(t.raised)
        .focusable(true)
        .keyboard_focus_only()
        .press_on_return()
        .on_press(move |s: &mut S, _: &mut Tx| go(s, name.clone(), false))
        .child(
            text(choice.name.clone())
                .font(type_::META)
                .color(t.ink)
                .max_lines(1)
                .grow(1.0)
                .min_w(0.0),
        )
        .children(choice.worktree.as_deref().map(|worktree| {
            row()
                .gap(4.0)
                .center_y()
                .help(worktree.to_owned())
                .child(icon(&FOLDER_GIT, 12.0).color(t.faint))
                .child(
                    text(worktree.rsplit('/').next().unwrap_or(worktree).to_owned())
                        .font(type_::META)
                        .color(t.faint),
                )
        }))
        .children((choice.name == current).then(|| icon(&CHECK, 12.0).color(t.accent)))
}

fn view<S: Host>(s: &S, layer: &mut Vec<El>) -> Option<El> {
    s.session()?;
    let held = s.store().get::<GitBranch>()?;
    let current = held.current.as_deref()?;
    let t = s.theme();
    let busy = s.busy();
    let badge = row()
        .key("branch")
        .role("button")
        .label(format!("Branch {current}"))
        .help(format!("Branch {current}"))
        .h(16.0)
        .px(6.0)
        .gap(4.0)
        .center_y()
        .border(1.0, t.edge)
        .min_w(0.0)
        .shrink()
        .focusable(!busy)
        .keyboard_focus_only()
        .press_on_return()
        .on_press(toggle::<S>)
        .child(icon(&GIT_BRANCH, 10.0).color(t.muted))
        .child(
            text(current.to_owned())
                .font(type_::CODE)
                .color(t.muted)
                .max_lines(1)
                .shrink(),
        );
    let needle = held.query.text.trim().to_lowercase();
    let shown: Vec<&Choice> = held
        .names
        .iter()
        .filter(|choice| choice.name.to_lowercase().contains(&needle))
        .collect();
    // The spaces around it are not part of a name; git judges the rest, and its names are case-sensitive.
    let wanted = held.query.text.trim().to_owned();
    let creatable =
        held.listed && !wanted.is_empty() && !held.names.iter().any(|choice| choice.name == wanted);
    let search = text_input(&held.query, type_::META)
        .key("branch-search")
        .label("Search branches")
        .placeholder("Search branches", t.faint)
        .color(t.ink)
        .single_line()
        .w_full()
        .px(8.0)
        .py(8.0)
        .on_edit(|s: &mut S| &mut s.store_mut().get_mut::<GitBranch>().query)
        .on_submit(|s: &mut S, _: &mut Tx| {
            let held = s.store_mut().get_mut::<GitBranch>();
            let wanted = held.query.text.trim().to_owned();
            if let Some(first) = held
                .names
                .iter()
                .find(|choice| choice.name.to_lowercase().contains(&wanted.to_lowercase()))
            {
                let name = first.name.clone();
                go(s, name, false);
            }
        });
    let list = col()
        .w_full()
        .max_h(LIST)
        .scroll(ScrollSpec::default())
        .pb(4.0)
        .children(
            shown
                .iter()
                .map(|choice| choice_row::<S>(t, choice, current)),
        )
        .children(creatable.then(|| {
            let name = wanted.clone();
            row()
                // ":" cannot be in a git name, so this row cannot share a branch's key.
                .key(format!("branch-create:{wanted}"))
                .w_full()
                .h(ROW)
                .px(8.0)
                .gap(8.0)
                .center_y()
                .role("option")
                .hover_fill(t.raised)
                .focusable(true)
                .keyboard_focus_only()
                .press_on_return()
                .on_press(move |s: &mut S, _: &mut Tx| go(s, name.clone(), true))
                .child(icon(&PLUS, 12.0).color(t.muted))
                .child(
                    text(format!("Create branch “{wanted}”"))
                        .font(type_::META)
                        .color(t.ink)
                        .max_lines(1),
                )
        }))
        .children((held.listed && shown.is_empty() && !creatable).then(|| {
            text("No branch matches.")
                .font(type_::META)
                .color(t.faint)
                .px(8.0)
                .py(8.0)
        }));
    Some(
        Popover::new("branch-popover")
            .label("Branch")
            .trigger(badge)
            .open(held.open && !busy)
            .placement(Placement::BottomStart)
            .width(WIDTH)
            .padding(4.0)
            .close_on_escape(true)
            .focus_return(true)
            .on_close(|s: &mut S| s.store_mut().get_mut::<GitBranch>().open = false)
            .child(
                col()
                    .w_full()
                    .child(search.border_sides([0.0, 0.0, 1.0, 0.0], t.edge_soft))
                    .child(list),
            )
            .build(t.kit(), layer),
    )
}

pub fn half<S: Host>() -> Half<S> {
    Half {
        status: vec![StatusItem {
            id: "branch",
            slot: "title",
            order: 0,
            view: view::<S>,
        }],
        poll: Some(poll::<S>),
        ..Half::default()
    }
}
