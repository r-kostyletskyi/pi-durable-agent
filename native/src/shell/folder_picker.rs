//! New session: pick a folder (web's `shell/folder-picker/`). The server's disk is browsed through `GET /api/fs` (not the
//! device's: the sessions run on the server), the stars are `GET`/`PUT /api/favourites`, and Open starts a session in the
//! folder (`POST /api/sessions`). Two lists, Home, Computer, the favourites and the recent folders on the left and the
//! folders of the one on screen on the right; the keys move the caret, which is the selection.
//!
//! The listing is a small machine (`Browse`): it asks for `path`, and until the answer comes the rows on screen name
//! the folder before it, so a key pressed meanwhile answers nothing (`fresh`).

#[cfg(test)]
mod tests;
mod view;

use std::collections::HashSet;

use pi_durable_agent_native_sdk as sdk;
use rune::Tx;

use crate::api::{FolderPage, Health};
use crate::composer::commands;
use crate::saver::Context;
use crate::stream::background;
use crate::{State, api};

pub use view::layer;

/// A folder as the server names folders: an absolute path, and no trailing slash.
pub fn bare_folder(path: &str) -> String {
    if path == "/" {
        return path.to_owned();
    }
    path.trim_end_matches('/').to_owned()
}

/// The folder one step up, or `None` at the root: the picker opens there, on the current folder's row.
pub fn parent_of(path: &str) -> Option<String> {
    let full = bare_folder(path);
    if full.is_empty() || full == "/" {
        return None;
    }
    // A relative path names no folder above it, so the picker keeps it as the one on screen.
    match full.rfind('/')? {
        0 => Some("/".to_owned()),
        cut => Some(full[..cut].to_owned()),
    }
}

/// The path split into the names a breadcrumb shows, each with the path up to it.
pub fn crumbs(path: &str) -> Vec<(String, String)> {
    let mut so_far = String::new();
    path.split('/')
        .filter(|part| !part.is_empty())
        .map(|part| {
            so_far.push('/');
            so_far.push_str(part);
            (part.to_owned(), so_far.clone())
        })
        .collect()
}

/// The row `by` steps from `from`, wrapping at the ends: neither arrow is a dead end. With no row in focus, the
/// first going down and the last going up.
pub fn next_row(rows: &[String], from: Option<&str>, by: isize) -> Option<String> {
    if rows.is_empty() {
        return None;
    }
    let len = rows.len() as isize;
    let at = from.and_then(|from| rows.iter().position(|row| row == from));
    Some(match at {
        None => rows[if by > 0 { 0 } else { rows.len() - 1 }].clone(),
        Some(at) => rows[(at as isize + by).rem_euclid(len) as usize].clone(),
    })
}

/// Where the folder on screen is listed from.
pub struct Browse {
    /// The folder the picker opened on: its own row is the caret's home, until a move leaves it.
    pub about: Option<String>,
    /// What the pane lists, and what `page` was read for once `listed` matches it.
    pub path: String,
    /// The folder a move back up left behind: its row is where the caret lands, not the first one.
    pub came_from: Option<String>,
    pub hidden: bool,
    pub page: Option<FolderPage>,
    pub listed: Option<String>,
    pub error: bool,
    /// The row the caret picked: Enter and Open start there, and it stays marked.
    pub selected: Option<String>,
    /// The row of the left list the caret last stood on, which Shift+Tab from the right list comes back to.
    pub left_at: Option<String>,
    /// The next page that lands puts the caret on its row: opening the picker and moving by key.
    pub refocus: bool,
    pub favourites: Vec<String>,
    /// The stored list is here: a star pressed before it would save one folder over all of them.
    pub favourites_loaded: bool,
    pub recent: Vec<String>,
    /// The folders an extension's option keeps out of the lists (a worktree, whose main checkout is the folder to
    /// pick), and the lists they were asked for.
    pub left_out: HashSet<String>,
    pub offer_asked: Option<String>,
    /// An option's `place` is running: a second Open would ask every option twice.
    pub opening: bool,
    /// What an option's `place` said last time: the option, and its words.
    pub problem: Option<(&'static str, String)>,
}

impl Browse {
    pub fn new(start: &str, recent: Vec<String>) -> Self {
        Self {
            about: Some(bare_folder(start)),
            path: parent_of(start).unwrap_or_else(|| start.to_owned()),
            came_from: None,
            hidden: false,
            page: None,
            listed: None,
            error: false,
            selected: None,
            left_at: None,
            refocus: true,
            favourites: Vec::new(),
            favourites_loaded: false,
            recent,
            left_out: HashSet::new(),
            offer_asked: None,
            opening: false,
            problem: None,
        }
    }

    /// Whether the lists keep `folder`: one an option leaves out is not offered.
    pub fn offered(&self, folder: &str) -> bool {
        !self.left_out.contains(folder)
    }

    /// The rows on screen answer for `path`; before they do, they name the folder before it.
    pub fn fresh(&self) -> bool {
        self.listed.as_deref() == Some(self.path.as_str())
    }

    /// The folder the pane shows: the page's own path, else the one asked for.
    pub fn picked(&self) -> &str {
        self.page
            .as_ref()
            .map_or(self.path.as_str(), |page| page.path.as_str())
    }

    /// The subfolders the pane draws: the folder the picker opened on stays among them even when its parent's list
    /// leaves it out (hidden), since Enter means it.
    pub fn subs(&self) -> Vec<crate::api::Dir> {
        let mut subs = self
            .page
            .as_ref()
            .map_or_else(Vec::new, |page| page.dirs.clone());
        // The folder the picker opened on stays, even when an option leaves it out: Enter means it.
        subs.retain(|dir| {
            self.about.as_deref() == Some(dir.path.as_str()) || self.offered(&dir.path)
        });
        if let Some(about) = &self.about
            && parent_of(about).as_deref() == Some(self.picked())
            && !subs.iter().any(|dir| dir.path == *about)
        {
            let name = about.rsplit('/').next().unwrap_or(about).to_owned();
            let dir = crate::api::Dir {
                name: name.clone(),
                path: about.clone(),
            };
            // Where the server's `localeCompare` puts it: among the others by name, ignoring case.
            let at = subs.partition_point(|dir| dir.name.to_lowercase() < name.to_lowercase());
            subs.insert(at, dir);
        }
        subs
    }

    /// The favourites, then the recent folders, those the right list does not already show: the left list.
    pub fn recents(&self) -> Vec<&String> {
        let mut seen = std::collections::HashSet::new();
        self.recent
            .iter()
            .filter(|folder| seen.insert(folder.as_str()))
            .filter(|folder| !self.favourites.contains(folder))
            .filter(|folder| self.offered(folder))
            .collect()
    }

    /// What Enter may pick: the rows on screen, Home and Computer, and the two stored lists.
    fn shown(&self) -> Vec<String> {
        let mut shown = Vec::new();
        if let Some(page) = &self.page {
            shown.push(page.home.clone());
            shown.push("/".to_owned());
        }
        shown.extend(self.subs().into_iter().map(|dir| dir.path));
        shown.extend(
            self.favourites
                .iter()
                .filter(|folder| self.offered(folder))
                .cloned(),
        );
        shown.extend(self.recents().into_iter().cloned());
        shown
    }

    /// The row the caret picked, while the lists still offer it: one they dropped is no target.
    pub fn kept(&self) -> Option<&str> {
        let selected = self.selected.as_deref()?;
        self.shown()
            .iter()
            .any(|row| row == selected)
            .then_some(selected)
    }

    /// Where a session starts: the row picked, else the folder on screen, else the one still to come.
    pub fn here(&self) -> String {
        if self.fresh() {
            self.kept().unwrap_or_else(|| self.picked()).to_owned()
        } else {
            self.about.clone().unwrap_or_else(|| self.path.clone())
        }
    }

    /// Opens `next` in the pane, with no row picked: the rows on screen are about to be its own. Moving up leaves the
    /// folder behind, and its row in the parent is where the caret belongs.
    pub fn go(&mut self, next: &str) {
        if next.is_empty() {
            return;
        }
        let here = self.picked().to_owned();
        self.came_from =
            (parent_of(&here).as_deref() == Some(bare_folder(next).as_str())).then_some(here);
        self.path = next.to_owned();
        // The picker has moved: the folder it opened on is no longer the caret's home.
        self.about = None;
        self.selected = None;
    }

    /// What came of reading `path` (with `hidden` as it was then): `true` when the pane must read again, a parent
    /// that cannot be read being no place to pick from, so it browses the folder it opened on.
    pub fn land(&mut self, path: &str, hidden: bool, answer: Result<FolderPage, String>) -> Land {
        if path != self.path || hidden != self.hidden {
            return Land::Stale;
        }
        match answer {
            Err(_) if self.about.as_ref().is_some_and(|about| *about != self.path) => {
                self.path = self.about.clone().unwrap_or_default();
                Land::Again
            }
            Err(_) => {
                self.page = None;
                self.listed = Some(path.to_owned());
                self.error = true;
                Land::Shown
            }
            Ok(page) => {
                self.page = Some(page);
                self.listed = Some(path.to_owned());
                self.error = false;
                Land::Shown
            }
        }
    }

    /// The row to stand on after a folder loads: the named folder's own row, so a move back up lands on the folder it
    /// left, and the first row when that folder is not one of them.
    pub fn row_after_land(&self) -> Option<String> {
        let rows: Vec<String> = self.subs().into_iter().map(|dir| dir.path).collect();
        let want = self.came_from.as_ref().or(self.about.as_ref());
        want.filter(|want| rows.contains(want))
            .cloned()
            .or_else(|| rows.first().cloned())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Land {
    Stale,
    Again,
    Shown,
}

/// What the picker is doing: shut, waiting to learn where the server runs, or open on a folder.
#[derive(Default)]
pub enum FolderPicker {
    #[default]
    Closed,
    /// A first session, with no row to start from: the server's own folder is asked for.
    Starting,
    Open(Box<Browse>),
}

/// The keys of the rows of the left list in order, which Up and Down walk there.
pub fn left_keys(browse: &Browse) -> Vec<String> {
    let mut keys = vec!["pick/left/home".to_owned(), "pick/left/root".to_owned()];
    keys.extend(
        browse
            .favourites
            .iter()
            .map(|folder| format!("pick/fav/{folder}")),
    );
    keys.extend(
        browse
            .recents()
            .iter()
            .map(|folder| format!("pick/recent/{folder}")),
    );
    keys
}

/// The key of a row in the right list, which `view` and the keys share.
pub fn dir_key(path: &str) -> String {
    format!("pick/dir/{path}")
}

/// Opens the picker where web does: on the folder of the open session (or of the one worked in last), under the
/// folder it belongs to when it is a worktree; with no session at all, where the server runs.
pub fn open(s: &mut State) {
    if !matches!(s.folder_picker, FolderPicker::Closed) {
        return;
    }
    let from = s
        .current
        .or(s.last_session)
        .and_then(|id| s.rows.iter().find(|row| row.id == id));
    let start = from.and_then(|row| row.under.clone().or_else(|| row.cwd.clone()));
    match start {
        Some(start) => begin(s, &start),
        None => {
            s.folder_picker = FolderPicker::Starting;
            background(
                s,
                |servers| api::health(&servers.current()),
                |s, tx, answer| {
                    if !matches!(s.folder_picker, FolderPicker::Starting) {
                        return false;
                    }
                    let start = answer.map_or_else(
                        |_| "/".to_owned(),
                        |Health { cwd, home }| {
                            if cwd.is_empty() { home } else { cwd }
                        },
                    );
                    s.folder_picker = FolderPicker::Closed;
                    begin(s, &start);
                    tx.instant();
                    true
                },
            );
        }
    }
}

/// The rows' folders, each once: where a session started from, shown as recent.
fn recent_of(s: &State) -> Vec<String> {
    s.rows
        .iter()
        .filter_map(|row| row.under.clone().or_else(|| row.cwd.clone()))
        .collect()
}

fn begin(s: &mut State, start: &str) {
    let browse = Browse::new(start, recent_of(s));
    s.folder_picker = FolderPicker::Open(Box::new(browse));
    fetch(s);
    background(
        s,
        |servers| api::favourites(&servers.current()),
        |s, _, answer| {
            let FolderPicker::Open(browse) = &mut s.folder_picker else {
                return false;
            };
            // A failed read is no favourites, but a star may still be pressed after it, as web has it.
            browse.favourites = answer.unwrap_or_default();
            browse.favourites_loaded = true;
            true
        },
    );
}

/// Reads `path`, off the UI thread; an answer for a path no longer asked for changes nothing.
pub fn fetch(s: &mut State) {
    let FolderPicker::Open(browse) = &s.folder_picker else {
        return;
    };
    let (path, hidden) = (browse.path.clone(), browse.hidden);
    let asked = (path.clone(), hidden);
    background(
        s,
        move |servers| {
            api::list_folders(
                &servers.current(),
                Some(path.as_str()).filter(|path| !path.is_empty()),
                hidden,
            )
        },
        move |s, tx, answer| {
            let FolderPicker::Open(browse) = &mut s.folder_picker else {
                return false;
            };
            match browse.land(&asked.0, asked.1, answer) {
                Land::Stale => false,
                Land::Again => {
                    fetch(s);
                    true
                }
                Land::Shown => {
                    let FolderPicker::Open(browse) = &mut s.folder_picker else {
                        return true;
                    };
                    if std::mem::take(&mut browse.refocus) {
                        match browse.row_after_land() {
                            Some(row) => tx.focus(dir_key(&row), true),
                            None => tx.focus("pick/right", true),
                        }
                    }
                    true
                }
            }
        },
    );
}

/// Moves the pane to `folder`.
pub fn go(s: &mut State, folder: &str, refocus: bool) {
    let FolderPicker::Open(browse) = &mut s.folder_picker else {
        return;
    };
    if folder.is_empty() {
        return;
    }
    browse.go(folder);
    browse.refocus = refocus;
    fetch(s);
}

pub fn set_hidden(s: &mut State, hidden: bool) {
    let FolderPicker::Open(browse) = &mut s.folder_picker else {
        return;
    };
    browse.hidden = hidden;
    fetch(s);
}

/// A star: the folder in or out of the favourites, written at once. Before the stored list is here nothing happens.
pub fn toggle_favourite(s: &mut State, folder: &str) {
    let FolderPicker::Open(browse) = &mut s.folder_picker else {
        return;
    };
    if !browse.favourites_loaded {
        return;
    }
    if let Some(at) = browse.favourites.iter().position(|each| each == folder) {
        browse.favourites.remove(at);
    } else {
        browse.favourites.push(folder.to_owned());
    }
    let list = browse.favourites.clone();
    let context = Context::of(s);
    s.sessions.favourites_saver.send(context, list);
}

/// Starts a session in `folder` and closes the picker; the session opens once the server has made it. An
/// extension's option that collected something says where first, off the UI thread, and its failure keeps the
/// picker open and is said beside the option.
pub fn open_in(s: &mut State, folder: &str) {
    let FolderPicker::Open(browse) = &s.folder_picker else {
        return;
    };
    let options: Vec<_> = crate::extensions::new_session(s)
        .map(|(_, option)| (option.id, option.blocked, option.place))
        .collect();
    if browse.opening || options.iter().any(|(_, blocked, _)| blocked(s).is_some()) {
        return;
    }
    let places: Vec<_> = options
        .iter()
        .filter_map(|(id, _, place)| place(s).map(|place| (*id, place)))
        .collect();
    if places.is_empty() {
        s.folder_picker = FolderPicker::Closed;
        commands::new_session(s, Some(folder.to_owned()));
        return;
    }
    if let FolderPicker::Open(browse) = &mut s.folder_picker {
        browse.opening = true;
        browse.problem = None;
    }
    let folder = folder.to_owned();
    background(
        s,
        move |servers| {
            let actions = sdk::Actions {
                server: servers.current(),
                call: api::action,
            };
            places.into_iter().try_fold(folder, |at, (id, place)| {
                place(&actions, &at).map_err(|message| (id, message))
            })
        },
        |s, _, answer| {
            let FolderPicker::Open(browse) = &mut s.folder_picker else {
                return false;
            };
            browse.opening = false;
            match answer {
                Ok(at) => {
                    s.folder_picker = FolderPicker::Closed;
                    commands::new_session(s, Some(at));
                }
                Err(problem) => browse.problem = Some(problem),
            }
            true
        },
    );
}

/// Asks the options which folders of the lists to leave out, once for each set of folders the lists hold.
pub fn offer(s: &mut State) {
    let FolderPicker::Open(browse) = &s.folder_picker else {
        return;
    };
    let mut folders: Vec<String> = browse.favourites.clone();
    folders.extend(browse.recent.iter().cloned());
    folders.extend(
        browse
            .page
            .iter()
            .flat_map(|page| page.dirs.iter().map(|dir| dir.path.clone())),
    );
    folders.sort();
    folders.dedup();
    // A NUL is the one byte a folder's name cannot hold.
    let asked = folders.join("\0");
    if browse.offer_asked.as_deref() == Some(asked.as_str()) {
        return;
    }
    let omits: Vec<_> = crate::extensions::new_session(s)
        .filter_map(|(_, option)| option.omit)
        .collect();
    if let FolderPicker::Open(browse) = &mut s.folder_picker {
        browse.offer_asked = Some(asked.clone());
    }
    if omits.is_empty() {
        return;
    }
    background(
        s,
        move |servers| {
            let actions = sdk::Actions {
                server: servers.current(),
                call: api::action,
            };
            // An option that cannot answer leaves the folders as they are.
            omits
                .iter()
                .flat_map(|omit| omit(&actions, &folders).unwrap_or_default())
                .collect::<HashSet<String>>()
        },
        move |s, _, left_out| {
            let FolderPicker::Open(browse) = &mut s.folder_picker else {
                return false;
            };
            if browse.offer_asked.as_deref() != Some(asked.as_str()) {
                return false;
            }
            browse.left_out = left_out;
            true
        },
    );
}

pub fn close(s: &mut State) {
    s.folder_picker = FolderPicker::Closed;
}

/// What a key means on a row (web's handler on the dialog): the arrows within a list, Tab across, Right into the
/// folder, Left up, Enter a new session where the caret is. `in_right` says which list the row is in; the pane itself
/// (a folder with no row to stand on) takes the keys too, as web's dialog takes them whole. The keys of the list are
/// worked out here, when one is pressed, and not carried by every row.
pub fn key(
    s: &mut State,
    tx: &mut Tx,
    event: &rune::KeyEvent,
    on: &str,
    folder: &str,
    in_right: bool,
) -> bool {
    use rune::Key;
    let FolderPicker::Open(browse) = &s.folder_picker else {
        return false;
    };
    // A folder being read answers none: its rows still name the folder before it.
    if !browse.fresh() {
        return false;
    }
    let plain = !event.mods.ctrl && !event.mods.alt && !event.mods.logo && !event.mods.cmd;
    let parent = browse.page.as_ref().and_then(|page| page.parent.clone());
    let first_right = browse.subs().first().map(|dir| dir_key(&dir.path));
    let here = browse.here();
    let left_at = browse.left_at.clone();
    match &event.key {
        Key::Down | Key::Up => {
            let by = if event.key == Key::Down { 1 } else { -1 };
            let keys: Vec<String> = if in_right {
                browse
                    .subs()
                    .into_iter()
                    .map(|dir| dir_key(&dir.path))
                    .collect()
            } else {
                left_keys(browse)
            };
            if let Some(next) = next_row(&keys, Some(on), by) {
                tx.focus(next, true);
            }
            true
        }
        // Tab crosses from the left list to the right one and comes back; elsewhere it is the platform's.
        Key::Tab if !in_right && !event.mods.shift => {
            tx.focus(first_right.unwrap_or_else(|| "pick/right".to_owned()), true);
            true
        }
        Key::Tab if in_right && event.mods.shift => {
            tx.focus(left_at.unwrap_or_else(|| "pick/left/home".to_owned()), true);
            true
        }
        Key::Right if in_right && plain => {
            go(s, folder, true);
            true
        }
        Key::Left if in_right && plain && parent.is_some() => {
            if let Some(parent) = parent {
                go(s, &parent, true);
            }
            true
        }
        Key::Enter if plain => {
            open_in(s, &here);
            true
        }
        _ => false,
    }
}
