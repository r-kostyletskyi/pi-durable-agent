//! The folders' terminals where the app lists folders: an icon on a folder's header in the session list, a group on
//! the home page, "New terminal" in a folder's and a session's menu, and the shortcut's command. Each opens the
//! folder's session (the open one when it works there, else the folder's newest) and the page on a tab.

use super::*;

/// The folders are read this often (seconds), so a tab made elsewhere shows within that time (web's 3 s).
const FOLDERS_EVERY: f64 = 3.0;
const FOLDERS: WakeKey = WakeKey::new(0x7465_726d_666f_6c64);

#[derive(Clone, Debug, Deserialize, Hash, PartialEq)]
pub(crate) struct FolderTabs {
    cwd: String,
    tabs: Vec<Tab>,
}

/// What outlives a switch to another folder: the folders with tabs, the tab each showed last, and a page to open.
#[derive(Default)]
pub(crate) struct Places {
    folders: Vec<FolderTabs>,
    read: Latest<Result<Vec<FolderTabs>, String>>,
    read_at: f64,
    /// The tab each folder showed last, by path.
    pub(crate) last: HashMap<String, u64>,
    /// A page to open once the folder's session is open: on a tab, or on a new one.
    pub(crate) intent: Option<(String, Option<u64>)>,
}

impl std::hash::Hash for Tab {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        (self.id, &self.title, self.exited).hash(state);
    }
}

/// Reads the folders with tabs every few seconds. True when they changed.
pub(crate) fn poll<S: Host>(s: &mut S, tx: &mut Tx) -> bool {
    let (actions, waker) = (s.actions(), s.waker());
    let places = s.store_mut().get_mut::<Places>();
    if let Some(waker) = waker {
        places.read.set_waker(waker);
    }
    if tx.clock() >= places.read_at {
        places.read_at = tx.clock() + FOLDERS_EVERY;
        places.read.request((), move |()| {
            parse(
                "folders",
                actions.call("terminal", "folders", None, &Value::Null),
            )
        });
    }
    tx.wake_at_key(FOLDERS, places.read_at);
    // A failed read keeps what was shown; the next one tries again.
    match places.read.take() {
        Some(Ok(folders)) if folders != places.folders => {
            places.folders = folders;
            true
        }
        _ => false,
    }
}

/// Opens `cwd`'s session and its page on `tab`, or on a new tab when `None`.
fn open_in<S: Host>(s: &mut S, cwd: &str, tab: Option<u64>) {
    let session = if s.cwd() == Some(cwd) {
        s.session()
    } else {
        // Sessions an agent started (`parent`) are not where a person works.
        s.sessions()
            .iter()
            .filter(|row| row.cwd == Some(cwd) && row.parent.is_none())
            .map(|row| row.id)
            .max()
    };
    let Some(session) = session else {
        return;
    };
    if s.session() != Some(session) {
        s.open_session(session);
    }
    s.store_mut().get_mut::<Places>().intent = Some((cwd.to_owned(), tab));
}

fn tabs_of<'a, S: Host>(s: &'a S, cwd: &str) -> Option<&'a [Tab]> {
    let places = s.store().get::<Places>()?;
    let found = places.folders.iter().find(|folder| folder.cwd == cwd)?;
    (!found.tabs.is_empty()).then_some(found.tabs.as_slice())
}

/// The icon on a folder's header, with its tab count: opens the page on the folder's last tab shown, or its oldest.
pub(crate) fn folder_item<S: Host>(s: &S, cwd: &str) -> Option<El> {
    let tabs = tabs_of(s, cwd)?;
    let t = s.theme();
    let path = cwd.to_owned();
    let count = tabs.len();
    let label = format!("{count} terminal{}", if count == 1 { "" } else { "s" });
    Some(
        row()
            .gap(2.0)
            .center_y()
            .child(
                icon_button::view(
                    t,
                    "terminal-folder",
                    &label,
                    &SQUARE_TERMINAL,
                    icon_button::ICON_SM,
                    None,
                )
                .on_press(move |s: &mut S| {
                    let last = s
                        .store()
                        .get::<Places>()
                        .and_then(|places| places.last.get(&path).copied());
                    let shown = last
                        .filter(|id| {
                            tabs_of(s, &path)
                                .is_some_and(|tabs| tabs.iter().any(|tab| tab.id == *id))
                        })
                        .or_else(|| {
                            tabs_of(s, &path)
                                .and_then(|tabs| tabs.first())
                                .map(|tab| tab.id)
                        });
                    open_in(s, &path, shown);
                }),
            )
            .child(text(count.to_string()).font(type_::META).color(t.faint)),
    )
}

/// What the folders' icons read, for the session list's version.
pub(crate) fn folder_version<S: Host>(s: &S) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    if let Some(places) = s.store().get::<Places>() {
        places.folders.hash(&mut hasher);
    }
    hasher.finish()
}

/// The home page's Terminals group: every folder with tabs, by its own name, its tabs under it.
pub(crate) fn home<S: Host>(s: &S) -> Option<El> {
    let places = s.store().get::<Places>()?;
    let folders: Vec<&FolderTabs> = places
        .folders
        .iter()
        .filter(|folder| !folder.tabs.is_empty())
        .collect();
    if folders.is_empty() {
        return None;
    }
    let t = s.theme();
    let groups = folders.into_iter().map(|folder| {
        let rows = folder.tabs.iter().map(|tab| {
            let (cwd, id) = (folder.cwd.clone(), tab.id);
            row()
                .key(format!("home-terminal/{}/{id}", folder.cwd))
                .role("button")
                .label(format!(
                    "{} in {}",
                    tab.title,
                    format::folder_name(Some(&folder.cwd))
                ))
                .w_full()
                .px(8.0)
                .py(6.0)
                .gap(8.0)
                .center_y()
                .hover_fill(t.raised.alpha(0.5))
                .focusable(true)
                .keyboard_focus_only()
                .press_on_return()
                .on_press(move |s: &mut S| open_in(s, &cwd, Some(id)))
                .child(icon(&SQUARE_TERMINAL, 14.0).color(t.muted))
                .child(
                    text(tab.title.clone())
                        .font(type_::UI)
                        .color(t.ink)
                        .max_lines(1),
                )
        });
        col()
            .w_full()
            .child(
                text(format::folder_name(Some(&folder.cwd)).to_owned())
                    .font(type_::CODE)
                    .color(t.muted)
                    .help(folder.cwd.clone())
                    .py(4.0)
                    .pl(8.0),
            )
            .children(rows)
    });
    let count: usize = places.folders.iter().map(|folder| folder.tabs.len()).sum();
    Some(
        col()
            .w_full()
            .child(
                // As the home page's own headings.
                text(format!("Terminals {count}"))
                    .font(type_::META)
                    .color(t.faint)
                    .py(6.0)
                    .pr(8.0)
                    .pl(24.0),
            )
            .children(groups),
    )
}

/// "New terminal" in a folder's menu: a shell in that folder, in its session.
pub(crate) fn new_in_folder<S: Host>(s: &mut S, _: &mut Tx, cwd: &str) {
    open_in(s, cwd, None);
}

/// "New terminal" in a session's menu: a shell in its folder, in that session.
pub(crate) fn new_in_session<S: Host>(s: &mut S, _: &mut Tx, session: u64) {
    let cwd = s
        .sessions()
        .iter()
        .find(|row| row.id == session)
        .and_then(|row| row.cwd.map(str::to_owned));
    let Some(cwd) = cwd else {
        return;
    };
    if s.session() != Some(session) {
        s.open_session(session);
    }
    s.store_mut().get_mut::<Places>().intent = Some((cwd, None));
}
