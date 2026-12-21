//! The session list (web's `shell/sessions/`): folders and sections, five sessions at a time, a row's menu, the
//! search, and the actions that change a session. `listing` works out what is drawn from the rows and the saved layout;
//! the other files draw it and answer what is pressed.

mod actions;
pub mod cursor;
mod dialogs;
mod folder;
mod layout;
mod listing;
mod menus;
mod row;
pub mod search;
mod section;
mod seen;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::rc::Rc;

use rune::memo::memo_with_hash;
use rune::{El, GrowthSpec, ScrollSpec, TextEdit, col, el, text};
use rune_kit::{MenuState, ScrollBar};

pub use actions::{ask_delete, start_rename};
pub use layout::{Layout, read as read_layout};
pub use seen::{Seen, check as check_seen};

use crate::folders::{FolderLayout, holding_row};
use crate::saver::Saver;
use crate::theme::text as type_;
use crate::{State, api};
use listing::{Filter, listing};

/// What a menu was opened on: the one `Menu` state is shared, and this says whose it is.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Session(u64),
    Folder(String),
    Section(String),
}

/// The rename form of a session.
pub struct Rename {
    pub id: u64,
    pub draft: TextEdit,
}

/// A deletion waiting for its answer.
pub struct Deleting {
    pub id: u64,
    pub title: String,
}

pub struct Search {
    pub open: bool,
    pub query: TextEdit,
}

pub struct Sessions {
    pub layout: Layout,
    /// The writes of the layout and of the picker's favourites, each in order and each waited for at a quit.
    pub layout_saver: Saver<FolderLayout>,
    pub favourites_saver: Saver<Vec<String>>,
    /// How many edits of the layout were made: a read that started before the last of them is stale.
    pub edits: u64,
    /// Whether the archive is shown in place of the sessions.
    pub archived: bool,
    pub search: Search,
    /// How many sessions each folder was opened to; one missing from it shows a page.
    pub counts: HashMap<String, usize>,
    /// The one menu that is open, and whose it is.
    pub menu: MenuState,
    pub menu_for: Option<Target>,
    pub renaming: Option<Rename>,
    pub deleting: Option<Deleting>,
    /// A folder's or a section's name being typed, in place of its heading.
    pub naming: Option<Target>,
    pub name_draft: TextEdit,
    /// A name field to open once its menu is gone, and when (`Tx::clock`): a menu gives the keyboard back to its
    /// button as it closes, and a field opened in that moment loses it at once.
    pub naming_next: Option<(Target, f64)>,
    /// A rename, archive or delete is on its way; the others wait.
    pub pending: bool,
    pub seen: Seen,
}

impl Sessions {
    /// Waits for what the writers have sent, up to two seconds each: a quit must not lose the last edit.
    pub fn close(&mut self) {
        let wait = std::time::Duration::from_secs(2);
        self.layout_saver.close(wait);
        self.favourites_saver.close(wait);
    }

    pub fn new(counts: HashMap<String, usize>) -> Self {
        Self {
            layout: Layout::default(),
            layout_saver: Saver::new(api::save_folder_layout, "Could not save the folder layout."),
            favourites_saver: Saver::new(
                |server, folders| api::save_favourites(server, folders),
                "Could not save the favourites.",
            ),
            edits: 0,
            archived: false,
            search: Search {
                open: false,
                query: TextEdit::default(),
            },
            counts,
            menu: MenuState::default(),
            menu_for: None,
            renaming: None,
            deleting: None,
            naming: None,
            name_draft: TextEdit::default(),
            naming_next: None,
            pending: false,
            seen: Seen::default(),
        }
    }
}

/// Wakes `poll` when a name field is due to open.
const NAMING: rune::WakeKey = rune::WakeKey::new(4);

/// Opens the name field that a menu's Rename or New section asked for, once the menu is gone; whether it opened.
pub fn poll(s: &mut State, tx: &mut rune::Tx) -> bool {
    let Some((target, at)) = s.sessions.naming_next.clone() else {
        return false;
    };
    if tx.clock() < at || s.sessions.menu.is_open() {
        tx.wake_at_key(NAMING, at.max(tx.clock() + 0.05));
        return false;
    }
    s.sessions.naming_next = None;
    menus::start_naming(s, tx, target, "");
    true
}

/// What the list is worked out from, as `listing` needs it.
fn listing_of(s: &State) -> listing::Listing<'_> {
    let kept = crate::extensions::session_kept(s);
    listing(
        &s.rows,
        s.sessions.layout.shown(),
        &Filter {
            archived: s.sessions.archived,
            query: &s.sessions.search.query.text,
            counts: &s.sessions.counts,
            current: s.current,
            kept: kept.as_deref(),
        },
    )
}

/// The scrolling list of folders, sections and sessions; `touch` is a finger, which has no hover to show a row's menu.
///
/// The rows are a `memo`: its version is every input they read, and nothing else moves them, so a streamed token
/// (which rebuilds the view) does not work the list out again. A heading's name being typed is built plainly: a live
/// field inside a kept subtree loses the keyboard as it is kept, and its `TextEdit` is no version.
pub fn list(s: &State, touch: bool) -> El {
    let rows = if s.sessions.naming.is_some() {
        rows(s, touch, None)
    } else {
        let version = (
            // Every edit of the rows, wherever it is made: `Rows` counts them.
            s.rows.edits(),
            s.sessions.layout.shown(),
            &s.sessions.search.query.text,
            s.sessions.archived,
            s.sessions
                .counts
                .iter()
                .collect::<std::collections::BTreeMap<_, _>>(),
            s.current,
            // The ages read "5m": a minute is as fine as they are. A date past a week is read in the OS's zone, which
            // is not asked for here (it reads the zone file): a change of zone shows by the next minute.
            (s.now / 60_000.0) as u64,
            s.theme.flavour,
            touch,
            // Whose menu is open, which keeps its button showing.
            s.sessions.menu.is_open().then_some(&s.sessions.menu_for),
            // What the extensions' items on the folders' headers and marks on the rows read, and what their filters keep.
            (
                crate::extensions::folder_items_version(s),
                crate::extensions::session_row_version(s),
                crate::extensions::session_kept(s),
            ),
        );
        let version = {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            version.hash(&mut hasher);
            hasher.finish()
        };
        memo_with_hash("rows", version, || rows(s, touch, Some(version)))
    };
    let list = col()
        .key("sessions")
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(rows)
        .scroll_bar(s.theme.kit());
    cursor::keys(list)
}

#[cfg(test)]
thread_local! {
    /// How many times the rows were worked out, for the test that says a streamed frame does not.
    pub static BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// One line of the list, owned, so the virtual rows' builders hold no borrow of the state. A session is found again
/// by its place in `State::rows`, checked against its id.
enum Item {
    Empty(&'static str),
    Section(section::Head),
    Folder(folder::Head),
    Session {
        id: u64,
        at: usize,
        ranges: Vec<(usize, usize)>,
        working: usize,
    },
    Pages {
        cwd: String,
        total: usize,
        open: usize,
    },
}

/// The list's lines, each keyed: what `listing` works out, flattened.
fn items(s: &State) -> Vec<(String, Item)> {
    let list = listing_of(s);
    let at: HashMap<u64, usize> = s
        .rows
        .iter()
        .enumerate()
        .map(|(at, row)| (row.id, at))
        .collect();
    let filtering = !s.sessions.search.query.text.trim().is_empty();
    let mut items = Vec::new();
    if let Some(words) = list.empty {
        items.push(("list/empty".to_owned(), Item::Empty(words)));
    }
    for block in list.blocks {
        if let Some(head) = &block.section {
            items.push((
                format!("section-block/{}", head.id),
                Item::Section(section::Head::of(head)),
            ));
        }
        for group in block.groups {
            let head = folder::Head::of(&group);
            items.push((format!("folder-group/{}", group.cwd), Item::Folder(head)));
            if group.folded {
                continue;
            }
            let (total, open) = (group.rows.len(), group.open);
            for entry in group.rows.into_iter().take(open) {
                let id = entry.session.id;
                items.push((
                    format!("list/row/{id}"),
                    Item::Session {
                        id,
                        at: at.get(&id).copied().unwrap_or(usize::MAX),
                        ranges: entry.ranges,
                        working: entry.working,
                    },
                ));
            }
            if folder::paged(total, filtering) {
                items.push((
                    format!("folder/{}/pages", group.cwd),
                    Item::Pages {
                        cwd: group.cwd,
                        total,
                        open,
                    },
                ));
            }
        }
    }
    items
}

/// The lines as virtual rows: only those near the screen are built, however many sessions a search shows. A row is
/// built during layout, outside the list's `memo`, so each keeps its own under the list's `version`.
fn rows(s: &State, touch: bool, version: Option<u64>) -> El {
    #[cfg(test)]
    BUILDS.with(|builds| builds.set(builds.get() + 1));
    let items: Rc<[(String, Item)]> = items(s).into();
    let keys_version = {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        for (key, _) in items.iter() {
            key.hash(&mut hasher);
        }
        hasher.finish()
    };
    let holding = holding_row(s.current, &s.rows);
    let keys = Rc::clone(&items);
    col()
        .key("rows")
        .w_full()
        .padding(6.0)
        .growth(GrowthSpec::default())
        .virtual_rows_key_with(
            items.len(),
            row::HEIGHT,
            move |_: &State, i, emit| emit(&keys[i].0),
            move |s: &State, i| {
                let (key, line) = &items[i];
                match version {
                    Some(version) => {
                        memo_with_hash(key.as_str(), version, || item(s, line, touch, holding))
                    }
                    None => item(s, line, touch, holding),
                }
            },
        )
        .virtual_rows_version(keys_version)
}

fn item(s: &State, item: &Item, touch: bool, holding: Option<u64>) -> El {
    let t = &s.theme;
    match item {
        Item::Empty(words) => text(*words)
            .font(type_::META)
            .color(t.faint)
            .role("status")
            .px(8.0)
            .py(12.0),
        Item::Section(head) => section::view(s, head, touch),
        Item::Folder(head) => folder::header(s, head, touch),
        // Indented under the header, so a row reads as part of its folder.
        Item::Session {
            id,
            at,
            ranges,
            working,
        } => col().w_full().pl(12.0).children(
            s.rows
                .get(*at)
                .filter(|row| row.id == *id)
                .map(|session| row::view(s, session, ranges, *working, touch, holding)),
        ),
        Item::Pages { cwd, total, open } => col()
            .w_full()
            .pl(12.0)
            .child(folder::pages(t, cwd, *total, *open)),
    }
}

/// The sessions of the collapsed rail, in the order the list draws them: those of folders that are not folded,
/// a page of five or what the open session needs, no search and no archive, what the extensions' filters keep.
pub fn rail_rows(s: &State) -> Vec<u64> {
    let kept = crate::extensions::session_kept(s);
    let list = listing(
        &s.rows,
        s.sessions.layout.shown(),
        &Filter {
            archived: false,
            query: "",
            counts: &s.sessions.counts,
            current: s.current,
            kept: kept.as_deref(),
        },
    );
    listing::visible(&list)
}

/// The rename form and the question before a delete, and the one menu that is open, over the whole window; the
/// extensions' filters' menus too, for the same reason.
pub fn dialogs(s: &State) -> Option<El> {
    let mut layer = Vec::new();
    menu_overlay(s, &mut layer);
    crate::extensions::session_filter_overlays(s, &mut layer);
    dialogs::view(s, &mut layer);
    (!layer.is_empty()).then(|| {
        el().key("sessions-layer")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .children(layer)
    })
}

/// The open menu of a row, a folder or a section, at the window's root and anchored to its `⋯` by key, so the list
/// that holds the `⋯` is neither clipped nor painted over it.
fn menu_overlay(s: &State, layer: &mut Vec<El>) {
    let Some(target) = s
        .sessions
        .menu_for
        .clone()
        .filter(|_| s.sessions.menu.is_open())
    else {
        return;
    };
    let t = &s.theme;
    match &target {
        Target::Session(id) => {
            if let Some(row) = s.rows.iter().find(|row| row.id == *id) {
                let pending = s.sessions.pending;
                menus::overlay(s, &target, layer, |menu| {
                    menus::session(
                        t,
                        *id,
                        row.archived,
                        pending,
                        menus::extensions(s, row, menu),
                    )
                });
            }
        }
        Target::Folder(cwd) => {
            let list = listing_of(s);
            if let Some(group) = list
                .blocks
                .iter()
                .flat_map(|block| &block.groups)
                .find(|group| group.cwd == *cwd)
            {
                let info = menus::FolderMenu {
                    cwd: &group.cwd,
                    color: group.color,
                    can_move_up: group.can_move_up,
                    can_move_down: group.can_move_down,
                    sections: &list.sections,
                    section: group.section.as_deref(),
                    full_order: &list.full_order,
                    up: group.above.as_deref(),
                    down: group.below.as_deref(),
                };
                menus::overlay(s, &target, layer, |menu| menus::folder(s, &info, menu));
            }
        }
        Target::Section(id) => {
            let list = listing_of(s);
            if let Some(section) = list
                .blocks
                .iter()
                .filter_map(|block| block.section.as_ref())
                .find(|section| section.id == *id)
            {
                menus::overlay(s, &target, layer, |menu| {
                    menus::section(
                        t,
                        id,
                        section.can_move_up,
                        section.can_move_down,
                        &list.full_order,
                        menu,
                    )
                });
            }
        }
    }
}
