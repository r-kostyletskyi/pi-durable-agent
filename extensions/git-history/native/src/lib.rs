//! The native half of `web.tsx`: the header's badge of changed lines and of unpushed and incoming commits, with
//! Push and a fast-forward Pull, and the Git history page in the conversation's place: the uncommitted changes and
//! the commits, one of them with its diffs and changed files, and Reword. Review (Plannotator) is web's only.

mod badge;
mod detail;
mod page;

use std::cell::Cell;
use std::rc::Rc;

use pi_durable_agent_native_sdk::rune::{Icon, Latest, TextEdit, Tx, WakeKey};
use pi_durable_agent_native_sdk::rune_kit::diff::{DiffState, FileDiff};
use pi_durable_agent_native_sdk::rune_kit::{FileNode, PaneState, TreeModel};
use pi_durable_agent_native_sdk::serde_json::{self, Value};
use pi_durable_agent_native_sdk::{Actions, Command, Half, Host, StatusItem};
use serde::Deserialize;

const FOLDER: &str = "git-history";
/// The uncommitted changes' place in the list; the server calls them `worktree`. A hash is hex, so never this.
const WORKING: &str = "working";
/// Web's first page of history, the step "Load older commits" adds, and the most the server lists.
const FIRST_PAGE: usize = 50;
const PAGE_STEP: usize = 50;
const MOST: usize = 200;

/// Lucide's `git-compare-arrows`, `arrow-up`, `arrow-down`, `arrow-left`, `x`, `refresh-cw`,
/// `chevron-right`, `check` and `pencil`, as `lucide-react` 1.88.0 ships them (ISC, `LICENSE.lucide`).
static GIT_COMPARE: Icon = Icon {
    name: "lucide-git-compare-arrows",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><circle cx="5" cy="6" r="3"/><path d="M12 6h5a2 2 0 0 1 2 2v7"/><path d="m15 9-3-3 3-3"/><circle cx="19" cy="18" r="3"/><path d="M12 18H7a2 2 0 0 1-2-2V9"/><path d="m9 15 3 3-3 3"/></g>"#,
};
static ARROW_UP: Icon = Icon {
    name: "lucide-arrow-up",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="m5 12 7-7 7 7"/><path d="M12 19V5"/></g>"#,
};
static ARROW_DOWN: Icon = Icon {
    name: "lucide-arrow-down",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M12 5v14"/><path d="m19 12-7 7-7-7"/></g>"#,
};
static ARROW_LEFT: Icon = Icon {
    name: "lucide-arrow-left",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="m12 19-7-7 7-7"/><path d="M19 12H5"/></g>"#,
};
static X: Icon = Icon {
    name: "lucide-x",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></g>"#,
};
static REFRESH: Icon = Icon {
    name: "lucide-refresh-cw",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"/><path d="M8 16H3v5"/></g>"#,
};
static CHEVRON_RIGHT: Icon = Icon {
    name: "lucide-chevron-right",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="m9 18 6-6-6-6"/></g>"#,
};
static CHEVRON_DOWN: Icon = Icon {
    name: "lucide-chevron-down",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="m6 9 6 6 6-6"/></g>"#,
};
static CHECK: Icon = Icon {
    name: "lucide-check",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M20 6 9 17l-5-5"/></g>"#,
};
static PENCIL: Icon = Icon {
    name: "lucide-pencil",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/><path d="m15 5 4 4"/></g>"#,
};

/// `refs.ts`'s `GitStats`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
struct Stats {
    added: u64,
    deleted: u64,
    ahead: u64,
    behind: u64,
    upstream: Option<String>,
    /// In a linked worktree, what the arrows compare with: the main checkout's branch.
    worktree: Option<Comparison>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
struct Comparison {
    base: String,
    ahead: u64,
    behind: u64,
}

/// `refs.ts`'s `Commit`; `at` is Unix milliseconds.
#[derive(Clone, Debug, Deserialize)]
struct Commit {
    hash: String,
    short: String,
    subject: String,
    body: String,
    author: String,
    at: f64,
    unpushed: bool,
    remote: bool,
}

/// `refs.ts`'s `History`: `changes` is how many files the working tree changes.
#[derive(Clone, Debug, Deserialize)]
struct History {
    upstream: Option<String>,
    ahead: u64,
    behind: u64,
    changes: u64,
    commits: Vec<Commit>,
    more: bool,
}

/// `refs.ts`'s `ChangedFile`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
struct ChangedFile {
    path: String,
    added: u64,
    deleted: u64,
    binary: bool,
}

/// `refs.ts`'s `Changes`, the patch already read into files off the UI thread.
struct Changes {
    files: Vec<ChangedFile>,
    truncated: bool,
    diffs: Vec<FileDiff>,
}

/// What the page shows: nothing (the conversation), the list, or one target of it.
#[derive(Clone, Debug, Default, PartialEq)]
enum Place {
    #[default]
    Closed,
    List,
    /// A commit's hash, or `WORKING`.
    Commit(String),
}

/// Push or Pull, from the badge: asking, on its way, or what Git said.
#[derive(Debug, Default, PartialEq)]
enum Sync {
    #[default]
    Idle,
    Confirm,
    Running,
    Failed(String),
}

/// The open target's changes; its lines and files are `GitHistory::lines` and `GitHistory::tree`.
enum Diff {
    Reading,
    Failed(String),
    Ready {
        files: Vec<ChangedFile>,
        truncated: bool,
        /// Files the patch does not carry: binary, or past the preview's size limit.
        outside: Vec<ChangedFile>,
    },
}

/// The Reword form's fields, and the save on its way or what refused it.
struct Reword {
    subject: TextEdit,
    body: TextEdit,
    saving: bool,
    error: Option<String>,
}

/// Everything is the open session's: another session starts from nothing, as web's items keyed by the session do.
#[derive(Default)]
struct GitHistory {
    session: Option<u64>,
    /// The badge: what its numbers were read for, when, and the answer.
    asked: Option<(u64, bool, u64)>,
    asked_at: f64,
    stats: Option<Stats>,
    stats_reads: Latest<(u64, Result<Option<Stats>, String>)>,
    sync: Sync,
    syncs: Latest<(u64, Result<Option<Stats>, String>)>,
    /// The page.
    place: Place,
    /// The folder, which keeps the commits read and the one last opened: a conversation is not the folder.
    repo: String,
    history: Option<History>,
    issue: Option<String>,
    loading: bool,
    limit: usize,
    histories: Latest<(u64, Result<History, String>)>,
    /// The list put the keyboard on a row once; a refresh must not take it again.
    landed: bool,
    /// The last commit shown when "Load older commits" was pressed: the keyboard goes to the one after it.
    older_from: Option<String>,
    /// The targets opened in this folder, newest first, and the last one: the list ticks and rings them.
    seen: Vec<String>,
    viewed: Option<String>,
    diff: Option<(String, Diff)>,
    /// The open target's lines, and its changed files by folder: a file's data is its index in `lines` and its
    /// counts.
    lines: DiffState,
    tree: TreeModel<FileNode<(usize, u32, u32)>>,
    diffs: Latest<(u64, String, Result<Changes, String>)>,
    reword: Option<Reword>,
    rewords: Latest<(u64, Result<(), String>)>,
    /// The changed-files column beside the diff, made with the saved width when a commit first opens.
    pane: Option<PaneState>,
    /// The page's laid-out size.
    size: [f32; 2],
    /// Where the diff is scrolled to, for the arrows: the view reports it from outside any handler.
    scroll: Rc<Cell<f32>>,
}

const STATS_WAKE: WakeKey = WakeKey::new(0x6769_7473_7461_7473);

fn held<S: Host>(s: &S) -> Option<&GitHistory> {
    s.store().get::<GitHistory>()
}

fn held_mut<S: Host>(s: &mut S) -> &mut GitHistory {
    s.store_mut().get_mut::<GitHistory>()
}

fn call<T: for<'de> Deserialize<'de>>(
    actions: &Actions,
    name: &str,
    session: u64,
    args: &Value,
) -> Result<T, String> {
    let answer = actions.call(FOLDER, name, Some(session), args)?;
    serde_json::from_value(answer).map_err(|_| format!("the {name} answer is malformed"))
}

fn poll<S: Host>(s: &mut S, tx: &mut Tx) -> bool {
    let (session, waker) = (s.session(), s.waker());
    let held = held_mut(s);
    let mut changed = false;
    if held.session != session {
        *held = GitHistory {
            session,
            ..GitHistory::default()
        };
        tx.cancel_wake(STATS_WAKE);
        changed = true;
    }
    if let Some(waker) = waker {
        held.stats_reads.set_waker(waker.clone());
        held.syncs.set_waker(waker.clone());
        held.histories.set_waker(waker.clone());
        held.diffs.set_waker(waker.clone());
        held.rewords.set_waker(waker);
    }
    changed |= badge::poll(s, tx);
    changed |= page::poll(s, tx);
    changed
}

/// The shortcut's command and the badge: the page, at `target` when given, or the conversation while the page
/// shows, as the terminal's button and shortcut do.
pub(crate) fn toggle<S: Host>(s: &mut S, tx: &mut Tx, target: Option<String>) {
    let shown =
        s.front_page() == Some(FOLDER) && held(s).is_some_and(|held| held.place != Place::Closed);
    if shown {
        page::close(s, tx);
    } else {
        page::open(s, tx, target);
    }
}

pub fn half<S: Host>() -> Half<S> {
    Half {
        status: vec![StatusItem {
            id: "stats",
            slot: "header",
            order: 0,
            view: badge::view::<S>,
        }],
        page: Some(page::view::<S>),
        poll: Some(poll::<S>),
        key: Some(page::key::<S>),
        commands: vec![Command {
            id: "extension.git-history.open",
            run: |s, tx| toggle(s, tx, None),
        }],
        ..Half::default()
    }
}
