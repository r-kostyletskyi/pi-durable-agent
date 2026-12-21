//! The native half of `web.tsx`: the worktree a session works in beside its title, with a popover to move to
//! another of its repository's worktrees or make one, and the × that removes one this server made; and the
//! option in the new-session picker that starts the session in a worktree, an existing one or a new one.

use pi_durable_agent_native_sdk::rune::{
    Color, El, Icon, KeyEvent, Latest, ScrollSpec, TextEdit, Tx, col, el, icon, row, text,
    text_input,
};
use pi_durable_agent_native_sdk::rune_kit::{
    ButtonVariant, Checkbox, Dialog, Menu, MenuCheckPlacement, MenuItem, MenuState, Placement,
    Popover,
};
use pi_durable_agent_native_sdk::serde_json::{self, Value, json};
use pi_durable_agent_native_sdk::text_button::{answer, destructive, plain};
use pi_durable_agent_native_sdk::theme::{Theme, text as type_, text::medium};
use pi_durable_agent_native_sdk::{
    Actions, Half, Host, NewSessionOption, PickerCx, Place, StatusItem, Tone, alert, command,
    icon_button, popover,
};
use serde::Deserialize;

const FOLDER: &str = "git-worktree";
/// What the main checkout is called wherever the repository's worktrees are offered.
const MAIN: &str = "Main checkout";
/// Web's `w-96` and `max-h-72`.
const WIDTH: f32 = 384.0;
const LIST: f32 = 288.0;
/// Web's `w-56`: the worktree's name field, and the picker's menu at most.
const FIELD: f32 = 224.0;
/// Web's `sm:max-w-md` for the question before a removal.
const DIALOG: f32 = 448.0;

// Lucide's icons, as `lucide-react` 1.88.0 ships them (ISC, `LICENSE.lucide`).
static FOLDER_GIT_2: Icon = Icon {
    name: "lucide-folder-git-2",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M18 19a5 5 0 0 1-5-5v8"/><path d="M9 20H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H20a2 2 0 0 1 2 2v5"/><circle cx="13" cy="12" r="2"/><circle cx="20" cy="19" r="2"/></g>"#,
};
static FOLDER_X: Icon = Icon {
    name: "lucide-folder-x",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/><path d="m9.5 10.5 5 5"/><path d="m14.5 10.5-5 5"/></g>"#,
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
static X: Icon = Icon {
    name: "lucide-x",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></g>"#,
};
static CHEVRON_DOWN: Icon = Icon {
    name: "lucide-chevron-down",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="m6 9 6 6 6-6"/></g>"#,
};

/// A worktree of the repository (`refs.ts`'s `WorktreeChoice`).
#[derive(Clone, Debug, Deserialize)]
struct Choice {
    /// The branch it is on.
    name: String,
    /// The folder a session starts in: the worktree's, or the one in it that matches the picked folder.
    path: String,
    /// The worktree's own folder.
    root: String,
    main: bool,
    current: bool,
}

/// The worktree of the open session (`refs.ts`'s `WorktreeState`).
#[derive(Clone, Debug, Deserialize)]
struct Worktree {
    name: String,
    folder: String,
    gone: bool,
    main: bool,
    ours: bool,
}

#[derive(Clone, Debug, Deserialize)]
struct Entered {
    moved: bool,
    path: String,
    empty: bool,
}

/// `refs.ts`'s `slugOf`: what a new worktree and its branch would be called.
fn slug_of(name: &str) -> String {
    let parts: Vec<String> = name
        .to_lowercase()
        .split('/')
        .map(|part| {
            // A run of anything else becomes one `-`, as web's `replace(/[^a-z0-9._-]+/g, "-")`.
            let mut kept = String::new();
            let mut run = false;
            for character in part.chars() {
                if character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-') {
                    kept.push(character);
                    run = false;
                } else if !run {
                    kept.push('-');
                    run = true;
                }
            }
            kept.trim_matches(|c| c == '-' || c == '.').to_owned()
        })
        .filter(|part| !part.is_empty())
        .collect();
    let joined: String = parts.join("/").chars().take(40).collect();
    joined.trim_end_matches(['-', '.', '/']).to_owned()
}

/// `refs.ts`'s `folderOf`: the folder a slug makes.
fn folder_of(slug: &str) -> String {
    slug.replace('/', "-")
}

/// A worktree's name in a menu and in the badge: its own folder's, never the branch it happens to be on.
fn folder_name(choice: &Choice) -> String {
    if choice.main {
        MAIN.to_owned()
    } else {
        choice
            .root
            .rsplit('/')
            .next()
            .unwrap_or(&choice.root)
            .to_owned()
    }
}

/// What a toast says when the badge reads a new name: a worktree change, made here or anywhere else. A session's
/// first read says nothing.
fn switched(before: Option<&Worktree>, after: Option<&Worktree>) -> Option<String> {
    match (before, after) {
        (Some(before), Some(after)) if before.name != after.name => {
            Some(format!("Worktree: {}", after.name))
        }
        _ => None,
    }
}

/// What the badge was read for: a new folder, a run ending, and a change its own commits do not show.
type Reading = (u64, String, bool, u64);

#[derive(Default)]
struct Worktrees {
    read_for: Option<Reading>,
    worktree: Option<Worktree>,
    reads: Latest<(u64, Option<Worktree>)>,
    open: bool,
    query: TextEdit,
    /// The row of the list the keys and the pointer mark.
    marked: usize,
    /// The repository's worktrees, with the folder they were read for: none until that folder's list lands.
    choices: Option<(String, Vec<Choice>)>,
    lists: Latest<(String, Result<Vec<Choice>, String>)>,
    pending: bool,
    moves: Latest<(u64, Result<Entered, String>)>,
    asking: bool,
    removing: bool,
    failure: Option<String>,
    removes: Latest<(u64, Result<(), String>)>,
    picker: Picker,
}

/// The picker option's: what it collected for the folder picked so far, which a closed picker forgets.
#[derive(Default)]
struct Picker {
    asked: Option<String>,
    choices: Option<(String, Vec<Choice>)>,
    reads: Latest<(String, Vec<Choice>)>,
    /// A new worktree, and its name: one answer of the two, never with `chosen`.
    on: bool,
    name: TextEdit,
    /// An existing worktree the session starts in instead of the picked folder.
    chosen: Option<Choice>,
    /// The name the last Open tried: a refusal is about it, and goes once the name changes.
    placed: std::cell::RefCell<Option<String>>,
    menu: MenuState,
}

fn call<T: for<'de> Deserialize<'de>>(
    actions: &Actions,
    name: &str,
    session: Option<u64>,
    args: &Value,
) -> Result<T, String> {
    let answer = actions.call(FOLDER, name, session, args)?;
    serde_json::from_value(answer).map_err(|_| format!("the {name} answer is malformed"))
}

fn poll<S: Host>(s: &mut S, tx: &mut Tx) -> bool {
    let reading = s.session().and_then(|id| {
        let cwd = s.cwd()?.to_owned();
        Some((id, cwd, s.busy(), s.revision()))
    });
    let picked = s.picker();
    let (actions, waker) = (s.actions(), s.waker());
    let held = s.store_mut().get_mut::<Worktrees>();
    if let Some(waker) = waker {
        held.reads.set_waker(waker.clone());
        held.lists.set_waker(waker.clone());
        held.moves.set_waker(waker.clone());
        held.removes.set_waker(waker.clone());
        held.picker.reads.set_waker(waker);
    }
    let mut changed = false;
    if held.read_for != reading {
        // Another session starts from nothing, as web's mark keyed by the session does.
        if held.read_for.as_ref().map(|r| r.0) != reading.as_ref().map(|r| r.0) {
            held.worktree = None;
            held.open = false;
            held.choices = None;
            held.asking = false;
            changed = true;
        }
        held.read_for = reading.clone();
        if let Some((id, cwd, ..)) = reading {
            held.reads.request(actions.clone(), move |actions| {
                let found =
                    call::<Option<Worktree>>(&actions, "state", Some(id), &json!({ "cwd": cwd }));
                (id, found.ok().flatten())
            });
        }
    }
    let open_id = held.read_for.as_ref().map(|r| r.0);
    let mut said = None;
    if let Some((id, found)) = held.reads.take()
        && Some(id) == open_id
    {
        said = switched(held.worktree.as_ref(), found.as_ref());
        held.worktree = found;
        changed = true;
    }
    if let Some((at, answer)) = held.lists.take() {
        match answer {
            Ok(choices) => held.choices = Some((at, choices)),
            Err(error) => {
                held.choices = None;
                s.notify(tx, error);
            }
        }
        changed = true;
    }
    if let Some(said) = said {
        s.toast(tx, Tone::Success, said);
    }
    let held = s.store_mut().get_mut::<Worktrees>();
    if let Some((id, answer)) = held.moves.take()
        && Some(id) == open_id
    {
        held.pending = false;
        match answer {
            Ok(entered) => {
                held.open = false;
                // The agent still has the old folder in its head; the draft tells it, and the person sends it.
                if entered.moved && !entered.empty {
                    s.append_draft(id, &format!("Worktree changed to {}.", entered.path));
                }
            }
            Err(error) => s.notify(tx, error),
        }
        changed = true;
    }
    let held = s.store_mut().get_mut::<Worktrees>();
    if let Some((id, answer)) = held.removes.take()
        && Some(id) == open_id
    {
        held.removing = false;
        match answer {
            Ok(()) => {
                held.asking = false;
                if let Some(worktree) = &mut held.worktree {
                    worktree.gone = true;
                }
            }
            Err(error) => held.failure = Some(error),
        }
        changed = true;
    }
    // The picker's option: a closed picker forgets it, as web's unmounted option does; another folder asks again.
    let picker = &mut held.picker;
    if picker.asked != picked {
        if picked.is_none() {
            *picker = Picker::default();
        } else {
            picker.choices = None;
            picker.chosen = None;
        }
        picker.asked = picked.clone();
        if let Some(cwd) = picked {
            picker.reads.request(actions, move |actions| {
                let found =
                    call(&actions, "worktrees", None, &json!({ "cwd": cwd })).unwrap_or_default();
                (cwd, found)
            });
        }
        changed = true;
    }
    if let Some((at, found)) = picker.reads.take()
        && picker.asked.as_deref() == Some(at.as_str())
    {
        picker.choices = Some((at, found));
        changed = true;
    }
    changed
}

fn toggle<S: Host>(s: &mut S, _: &mut Tx) {
    if s.busy() {
        return;
    }
    let (Some(id), Some(cwd)) = (s.session(), s.cwd().map(str::to_owned)) else {
        return;
    };
    let actions = s.actions();
    let held = s.store_mut().get_mut::<Worktrees>();
    if held.pending {
        return;
    }
    held.open = !held.open;
    if held.open {
        held.query = TextEdit::default();
        held.marked = 0;
        // Read on every open: nothing is made against a list this folder never gave.
        held.lists.request(actions, move |actions| {
            let found = call(&actions, "worktrees", Some(id), &json!({ "cwd": cwd }));
            (cwd, found)
        });
    }
}

/// Moves the session to `root`, or (`create`) makes a worktree called `name` and moves it there.
fn go<S: Host>(s: &mut S, name: String, create: bool) {
    let Some(id) = s.session() else {
        return;
    };
    let actions = s.actions();
    let held = s.store_mut().get_mut::<Worktrees>();
    if held.pending {
        return;
    }
    held.pending = true;
    held.moves.request(actions, move |actions| {
        let entered = if create {
            call(&actions, "create", Some(id), &json!({ "name": name }))
        } else {
            call(&actions, "move", Some(id), &json!({ "worktree": name }))
        };
        (id, entered)
    });
}

/// One row of the popover's list: a worktree to move to, or a name to make one with.
enum Entry {
    Go(Choice),
    Create { slug: String, name: String },
}

/// The rows the query leaves, a new worktree last when the name is free, and whether the folder's list is in.
fn entries(held: &Worktrees, worktree: &Worktree, cwd: &str) -> (Vec<Entry>, bool) {
    let choices: &[Choice] = match &held.choices {
        Some((at, choices)) if at == cwd => choices,
        _ => &[],
    };
    let listed = matches!(&held.choices, Some((at, _)) if at == cwd);
    let wanted = held.query.text.trim().to_owned();
    let needle = wanted.to_lowercase();
    // Either name finds a worktree: the folder it is, and the branch it is on.
    let mut rows: Vec<Entry> = choices
        .iter()
        .filter(|choice| {
            folder_name(choice).to_lowercase().contains(&needle)
                || choice.name.to_lowercase().contains(&needle)
        })
        .cloned()
        .map(Entry::Go)
        .collect();
    // A folder or a branch that is already there is that worktree to pick, never a second one beside it.
    let slug = slug_of(&wanted);
    let taken = choices.iter().any(|choice| {
        folder_name(choice).to_lowercase() == needle
            || folder_name(choice) == folder_of(&slug)
            || choice.name == wanted
            || choice.name == slug
    });
    if !worktree.gone && listed && !slug.is_empty() && !taken {
        rows.push(Entry::Create { slug, name: wanted });
    }
    (rows, listed)
}

fn pick<S: Host>(s: &mut S, entry: Entry) {
    match entry {
        Entry::Go(choice) => go(s, choice.root, false),
        Entry::Create { name, .. } => go(s, name, true),
    }
}

/// The search box's keys: the arrows move the mark, Enter picks the marked row.
fn keys<S: Host>(s: &mut S, event: &KeyEvent, _: &mut Tx) -> bool {
    let Some(cwd) = s.cwd().map(str::to_owned) else {
        return false;
    };
    let held = s.store_mut().get_mut::<Worktrees>();
    let Some(worktree) = &held.worktree else {
        return false;
    };
    let (rows, _) = entries(held, worktree, &cwd);
    match command::step(event, held.marked, rows.len()) {
        command::Step::Mark(at) => {
            held.marked = at;
            true
        }
        command::Step::Pick(at) => {
            if let Some(entry) = rows.into_iter().nth(at) {
                pick(s, entry);
            }
            true
        }
        command::Step::Pass => false,
    }
}

fn entry_row<S: Host>(t: &Theme, at: usize, entry: &Entry, marked: bool) -> El {
    let (key, label) = match entry {
        Entry::Go(choice) => (format!("worktree/{}", choice.root), folder_name(choice)),
        // A worktree's root is an absolute path, so no row can share this key.
        Entry::Create { slug, .. } => (
            format!("worktree-create:{slug}"),
            format!("Create worktree “{slug}”"),
        ),
    };
    let item = command::item(t, key, label.clone(), marked)
        // The mark follows the pointer, as cmdk's does.
        .on_hover_change(move |s: &mut S, over: bool, _: &mut Tx| {
            if over {
                s.store_mut().get_mut::<Worktrees>().marked = at;
            }
        });
    match entry {
        Entry::Go(choice) => {
            // The branch, when it is not the folder's name, goes to the row's end (web's `ml-auto`); the check follows.
            let branch = (!choice.main && choice.name != label).then(|| {
                text(choice.name.clone())
                    .font(type_::META)
                    .color(t.faint)
                    .max_lines(1)
                    .shrink()
            });
            let root = choice.root.clone();
            item.on_press(move |s: &mut S, _: &mut Tx| go(s, root.clone(), false))
                .child(command::words(t, label))
                .children(branch.map(|branch| row().grow(1.0).justify_end().child(branch)))
                .children(choice.current.then(|| icon(&CHECK, 12.0).color(t.accent)))
        }
        Entry::Create { name, .. } => {
            let name = name.clone();
            item.on_press(move |s: &mut S, _: &mut Tx| go(s, name.clone(), true))
                .child(icon(&PLUS, 12.0).color(t.ink))
                .child(command::words(t, label))
        }
    }
}

fn popover_body<S: Host>(t: &Theme, held: &Worktrees, worktree: &Worktree, cwd: &str) -> El {
    let (rows, listed) = entries(held, worktree, cwd);
    let search = command::search(
        t,
        &held.query,
        "worktree-search",
        "Search worktrees",
        |s: &mut S| &mut s.store_mut().get_mut::<Worktrees>().query,
    )
    .on_key_preview(keys::<S>)
    // A new query marks its first row again, as cmdk does.
    .on_input_change(|s: &mut S, _: &mut Tx| s.store_mut().get_mut::<Worktrees>().marked = 0);
    col().w_full().child(search).child(
        col()
            .w_full()
            .max_h(LIST)
            .scroll(ScrollSpec::default())
            .pb(4.0)
            .children(
                rows.iter()
                    .enumerate()
                    .map(|(at, entry)| entry_row::<S>(t, at, entry, at == held.marked)),
            )
            .children(
                (listed && rows.is_empty()).then(|| command::empty(t, "No worktree matches.")),
            ),
    )
}

/// The worktree a session works in, named by its folder. Shown on a phone too, unlike the branch badge: it is
/// the one way to leave a worktree, and a session whose folder is gone cannot work at all.
fn mark<S: Host>(s: &S, layer: &mut Vec<El>) -> Option<El> {
    s.session()?;
    let cwd = s.cwd()?;
    let held = s.store().get::<Worktrees>()?;
    let worktree = held.worktree.as_ref()?;
    let t = s.theme();
    let busy = s.busy();
    let ink = if worktree.gone { t.danger } else { t.muted };
    let help = if worktree.gone {
        format!(
            "The worktree {} was deleted: choose a checkout to move this session",
            worktree.name
        )
    } else if worktree.main {
        format!("The main checkout {}", worktree.folder)
    } else if worktree.ours {
        format!("Worktree {}, made by this server", worktree.folder)
    } else {
        format!("Worktree {}, made elsewhere", worktree.folder)
    };
    let badge = row()
        .key("worktree")
        .role("button")
        .label(help.clone())
        .help(help)
        .h(16.0)
        .px(6.0)
        .gap(4.0)
        .center_y()
        .border(
            1.0,
            if worktree.gone {
                t.danger.alpha(0.4)
            } else {
                t.edge
            },
        )
        .fill(if worktree.gone {
            t.danger.alpha(0.15)
        } else {
            Color::TRANSPARENT
        })
        .min_w(0.0)
        .shrink()
        .focusable(!busy)
        .keyboard_focus_only()
        .press_on_return()
        .on_press(toggle::<S>)
        .child(
            icon(
                if worktree.gone {
                    &FOLDER_X
                } else {
                    &FOLDER_GIT_2
                },
                10.0,
            )
            .color(ink),
        )
        .child(
            text(worktree.name.clone())
                .font(type_::CODE)
                .color(ink)
                .max_lines(1)
                .shrink(),
        );
    let popover = popover::lazy(
        Popover::new("worktree-popover")
            .label("Worktree")
            .trigger(badge)
            .open(held.open && !busy)
            .placement(Placement::BottomStart)
            .width(WIDTH)
            .padding(4.0)
            .close_on_escape(true)
            .focus_return(true)
            .on_close(|s: &mut S| s.store_mut().get_mut::<Worktrees>().open = false),
        held.open && !busy,
        || popover_body::<S>(t, held, worktree, cwd),
    )
    .build(t.kit(), layer);
    // Beside the pill, not in it: the pill is the popover's trigger.
    let remove = (worktree.ours && !worktree.gone).then(|| {
        // Web's `size-3.5` button with a `size-3` ×, in the faint ink.
        icon_button::with(
            t,
            "worktree-remove",
            &format!("Remove the worktree {}", worktree.name),
            icon(&X, 12.0).color(t.faint),
            14.0,
            None,
        )
        .on_press(|s: &mut S, tx: &mut Tx| {
            let held = s.store_mut().get_mut::<Worktrees>();
            held.asking = true;
            held.failure = None;
            // Web's question opens on No, with its ring.
            tx.focus("worktree-remove-no", true);
        })
    });
    Some(
        row()
            .gap(2.0)
            .center_y()
            .min_w(0.0)
            .child(popover)
            .children(remove),
    )
}

/// Asks before a worktree this server made is removed, and removes it: the answer closes the question.
fn question<S: Host>(s: &S, layer: &mut Vec<El>) {
    let Some(held) = s.store().get::<Worktrees>() else {
        return;
    };
    let (Some(worktree), true) = (&held.worktree, held.asking) else {
        return;
    };
    let t = s.theme();
    let removing = held.removing;
    let sure = if removing {
        "Removing…"
    } else {
        "Remove worktree"
    };
    let title = format!("Remove the worktree {}?", worktree.name);
    let words = format!(
        "{} goes, with everything in it that is not committed. What is committed stays on the branch {}. The session stays too, but nothing it runs will work until a folder is there again.",
        worktree.folder, worktree.name
    );
    let yes = answer(destructive(t, sure), sure, true)
        .disabled(removing)
        .on_press(|s: &mut S| {
            let (Some(id), Some(cwd)) = (s.session(), s.cwd().map(str::to_owned)) else {
                return;
            };
            let actions = s.actions();
            let held = s.store_mut().get_mut::<Worktrees>();
            held.removing = true;
            held.failure = None;
            held.removes.request(actions, move |actions| {
                let removed = actions
                    .call(FOLDER, "remove", Some(id), &json!({ "cwd": cwd }))
                    .map(drop);
                (id, removed)
            });
        })
        .build(t.kit())
        .key("worktree-remove-yes");
    let no = answer(plain("No", ButtonVariant::GhostMuted), "No", false)
        .disabled(removing)
        .on_press(|s: &mut S| close_question(s))
        .build(t.kit())
        .key("worktree-remove-no");
    let header = col()
        .w_full()
        .gap(2.0)
        .px(12.0)
        .py(10.0)
        .child(
            text(title.clone())
                .font(medium(type_::INTERFACE))
                .color(t.ink)
                .wrap(),
        )
        .child(text(words.clone()).font(type_::META).color(t.muted).wrap());
    Dialog::alert("worktree-remove", title)
        .open(true)
        .header(false)
        .description(words)
        .width(DIALOG)
        .fit()
        .child(
            col().w_full().child(header).children(
                held.failure
                    .as_deref()
                    .map(|failure| alert::view(t, failure).mx(12.0).mb(4.0)),
            ),
        )
        .footer(row().gap(8.0).child(no).child(yes))
        .on_close(|s: &mut S| close_question(s))
        .build(t.kit(), layer);
}

fn close_question<S: Host>(s: &mut S) {
    let held = s.store_mut().get_mut::<Worktrees>();
    if !held.removing {
        held.asking = false;
        held.failure = None;
    }
}

/// Where the session starts: the picked folder or one of the repository's worktrees, read when the folder
/// changes, and a new worktree made here — one answer of the two, never both.
fn option<S: Host>(s: &S, cx: &PickerCx<'_>, layer: &mut Vec<El>) -> El {
    let t = s.theme();
    let empty = Picker::default();
    let picker = s
        .store()
        .get::<Worktrees>()
        .map_or(&empty, |held| &held.picker);
    let choices: &[Choice] = match (&picker.choices, cx.cwd) {
        (Some((at, choices)), Some(cwd)) if at == cwd => choices,
        _ => &[],
    };
    let mine = choices.iter().find(|choice| choice.current);
    let others: Vec<&Choice> = choices.iter().filter(|choice| !choice.current).collect();
    let here = match mine {
        Some(choice) if !choice.main => choice.name.clone(),
        _ => MAIN.to_owned(),
    };
    let on = picker.on;
    let menu = (!others.is_empty()).then(|| {
        let label = picker
            .chosen
            .as_ref()
            .map_or(here.clone(), |chosen| chosen.name.clone());
        let trigger = row()
            .key("worktree-pick")
            .role("button")
            .label("Worktree")
            .h(28.0)
            .px(8.0)
            .gap(4.0)
            .center_y()
            .max_w(FIELD)
            .fill(t.raised)
            .child(icon(&FOLDER_GIT_2, 16.0).color(t.ink))
            .child(
                text(label)
                    .font(type_::META)
                    .color(t.ink)
                    .max_lines(1)
                    .shrink(),
            )
            .child(icon(&CHEVRON_DOWN, 16.0).color(t.ink));
        let chosen = picker.chosen.as_ref().map(|chosen| chosen.path.clone());
        let mut menu = Menu::new("worktree-pick-menu")
            .label("Worktree")
            .trigger(trigger)
            .open_state(&picker.menu, |s: &mut S| {
                &mut s.store_mut().get_mut::<Worktrees>().picker.menu
            })
            .placement(Placement::TopStart)
            // Web's radio items: an accent check at the start of the chosen one.
            .check_placement(MenuCheckPlacement::Leading)
            .check_color(t.accent)
            .item(
                MenuItem::new(here.clone())
                    .key("worktree-pick/here")
                    .checked(chosen.is_none())
                    .on_select(|s: &mut S| {
                        let picker = &mut s.store_mut().get_mut::<Worktrees>().picker;
                        picker.on = false;
                        picker.chosen = None;
                    }),
            );
        for choice in others {
            let picked = choice.clone();
            menu = menu.item(
                MenuItem::new(choice.name.clone())
                    .key(format!("worktree-pick/{}", choice.path))
                    .checked(chosen.as_deref() == Some(choice.path.as_str()))
                    // Picking a worktree is the other answer to a new one.
                    .on_select(move |s: &mut S| {
                        let picker = &mut s.store_mut().get_mut::<Worktrees>().picker;
                        picker.on = false;
                        picker.chosen = Some(picked.clone());
                    }),
            );
        }
        menu.build(t.kit(), layer)
    });
    let checkbox = Checkbox::new(on)
        .label("New worktree")
        .on_toggle_tx(move |s: &mut S, tx: &mut Tx| {
            // A worktree and a new one are one answer: the other goes off.
            let picker = &mut s.store_mut().get_mut::<Worktrees>().picker;
            picker.on = !on;
            picker.chosen = None;
            // Ticking the box asks for the name next, so put the caret there.
            if !on {
                tx.focus("worktree-name", true);
            }
        })
        .build(t.kit());
    // An empty name is not a mistake yet, only unfinished: only a name that was given and refused is said, until
    // it changes.
    let name = picker.name.text.trim();
    let failed = cx
        .refused
        .filter(|_| on && !name.is_empty() && picker.placed.borrow().as_deref() == Some(name));
    let field = on.then(|| {
        // Web's `Input`: the sunken box, `h-8 px-2`, in the interface size; red once a given name is refused.
        let refused = failed.is_some();
        text_input(&picker.name, type_::INTERFACE)
            .key("worktree-name")
            .label("Worktree name")
            .color(t.ink)
            .single_line()
            .w(FIELD)
            .h(32.0)
            .px(8.0)
            .center_y()
            .fill(t.sunken)
            .border(1.0, if refused { t.danger } else { t.edge })
            .on_edit(|s: &mut S| &mut s.store_mut().get_mut::<Worktrees>().picker.name)
    });
    // From `sm` the field's room is kept, unseen, so the row does not jump when the box is ticked; on a phone it
    // would be a line of its own, empty, so it takes none until then.
    let field = field.or_else(|| (!cx.narrow).then(|| el().w(FIELD).h(32.0)));
    col()
        .w_full()
        .gap(4.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .flex_wrap()
                .children(menu)
                .child(checkbox)
                .children(field),
        )
        .children(failed.map(|failure| alert::view(t, failure)))
}

fn blocked<S: Host>(s: &S) -> Option<String> {
    let picker = &s.store().get::<Worktrees>()?.picker;
    (picker.on && picker.name.text.trim().is_empty()).then(|| "Name the worktree.".to_owned())
}

fn place<S: Host>(s: &S) -> Option<Place> {
    let picker = &s.store().get::<Worktrees>()?.picker;
    if let Some(chosen) = &picker.chosen {
        let path = chosen.path.clone();
        return Some(Box::new(move |_: &Actions, _: &str| Ok(path)));
    }
    if !picker.on {
        return None;
    }
    let name = picker.name.text.trim().to_owned();
    picker.placed.replace(Some(name.clone()));
    Some(Box::new(move |actions: &Actions, cwd: &str| {
        if name.is_empty() {
            return Err("Name the worktree.".to_owned());
        }
        let made: Value = call(actions, "make", None, &json!({ "cwd": cwd, "name": name }))?;
        made.get("path")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| "the made worktree has no folder".to_owned())
    }))
}

/// The picker leaves the worktrees out of its lists: their repository's folder is the one to pick.
fn omit(actions: &Actions, folders: &[String]) -> Result<Vec<String>, String> {
    call(actions, "linked", None, &json!({ "folders": folders }))
}

pub fn half<S: Host>() -> Half<S> {
    Half {
        status: vec![StatusItem {
            id: "worktree",
            slot: "title",
            order: 0,
            view: mark::<S>,
        }],
        new_session: vec![NewSessionOption {
            id: "worktree",
            view: option::<S>,
            blocked: blocked::<S>,
            omit: Some(omit),
            place: place::<S>,
        }],
        overlay: Some(question::<S>),
        poll: Some(poll::<S>),
        ..Half::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_becomes_the_slug_web_makes_of_it() {
        assert_eq!(slug_of("Fix the Composer!"), "fix-the-composer");
        assert_eq!(slug_of("feat/New  Thing/"), "feat/new-thing");
        assert_eq!(slug_of("..hidden--"), "hidden");
        assert_eq!(slug_of("a".repeat(50).as_str()), "a".repeat(40));
        assert_eq!(slug_of("x/-"), "x");
        assert_eq!(slug_of("a- b"), "a--b");
        assert_eq!(folder_of("feat/new-thing"), "feat-new-thing");
    }

    #[test]
    fn only_a_new_name_after_a_first_read_says_the_worktree_changed() {
        let named = |name: &str| Worktree {
            name: name.to_owned(),
            folder: format!("/repo/{name}"),
            gone: false,
            main: false,
            ours: true,
        };
        let (fix, main) = (named("fix-auth"), named(MAIN));
        assert_eq!(switched(None, Some(&fix)), None);
        assert_eq!(switched(Some(&fix), Some(&fix)), None);
        assert_eq!(switched(Some(&fix), None), None);
        assert_eq!(
            switched(Some(&fix), Some(&main)),
            Some("Worktree: Main checkout".to_owned())
        );
    }
}
