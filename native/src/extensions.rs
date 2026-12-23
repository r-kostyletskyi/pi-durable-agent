//! The extensions' native halves: crates `build.rs` links, drawn while the server lists their folder as on. The
//! core names none of them; `halves` is generated from the folders.

use pi_durable_agent_native_sdk::{
    Actions, DetailsCx, FolderMenuItem, Half, Host, NewSessionOption, PageCx, SessionMenuItem,
    SessionRow, StatusItem, Store, ToolView,
};
use rune::{El, Icon, Ime, KeyEvent, Tx, Waker, el, row};

use crate::State;
use crate::api;
use crate::composer;
use crate::composer::notice::{self, Tone};
use crate::shell::folder_picker::FolderPicker;
use crate::theme::Theme;
use pi_durable_agent_native_sdk as sdk;

include!(concat!(env!("OUT_DIR"), "/halves.rs"));

impl Host for State {
    fn theme(&self) -> &Theme {
        &self.theme
    }

    fn session(&self) -> Option<u64> {
        self.current
    }

    fn busy(&self) -> bool {
        self.current.is_some() && self.conversation.live.busy
    }

    fn cwd(&self) -> Option<&str> {
        self.open_row()?.cwd.as_deref()
    }

    fn model(&self) -> Option<&str> {
        self.open_row()?.model.as_deref()
    }

    fn revision(&self) -> u64 {
        self.conversation.live.revision.unwrap_or(0)
    }

    fn toast(&mut self, tx: &mut Tx, tone: sdk::Tone, text: String) {
        let tone = match tone {
            sdk::Tone::Error => Tone::Error,
            sdk::Tone::Warn => Tone::Warn,
            sdk::Tone::Success => Tone::Success,
        };
        notice::say(self, tx, tone, text);
    }

    fn open_session(&mut self, session: u64) {
        crate::stream::open(self, session);
    }

    fn now(&self) -> f64 {
        self.now
    }

    fn pref(&self, key: &str) -> Option<String> {
        self.prefs.get(key)
    }

    fn set_pref(&self, key: &str, value: String) {
        self.prefs.set(key, value);
    }

    fn sessions(&self) -> Vec<SessionRow<'_>> {
        self.rows.iter().map(row_of).collect()
    }

    fn picker(&self) -> Option<String> {
        match &self.folder_picker {
            FolderPicker::Open(browse) => Some(browse.here()),
            _ => None,
        }
    }

    fn settings_open(&self) -> bool {
        self.shell.settings
    }

    fn window_focused(&self) -> bool {
        self.shell.focused
    }

    fn details_open(&self) -> Option<&str> {
        self.settings.finder.as_ref()?;
        self.settings.extensions.selected.as_deref()
    }

    fn append_draft(&mut self, session: u64, text: &str) {
        let before = composer::draft_of(self, session);
        let next = if before.trim().is_empty() {
            text.to_owned()
        } else {
            format!("{before}\n\n{text}")
        };
        composer::set_draft(self, session, &next);
    }

    fn draft(&self) -> Option<(&str, std::ops::Range<usize>)> {
        self.current?;
        let (start, end) = self.draft.range();
        Some((&self.draft.text, start..end))
    }

    fn set_draft(&mut self, text: String, caret: usize) {
        if self.current.is_some() {
            self.draft.replace_text_recorded(text);
            self.draft.set_caret(caret);
        }
    }

    fn alert_session(&mut self, tx: &mut Tx, session: u64, title: String, description: String) {
        notice::say_session(self, tx, Tone::Success, session, title, Some(description));
    }

    fn store(&self) -> &Store {
        &self.store
    }

    fn store_mut(&mut self) -> &mut Store {
        &mut self.store
    }

    fn actions(&self) -> Actions {
        Actions {
            server: self.servers.current(),
            call: api::action,
        }
    }

    fn waker(&self) -> Option<Waker> {
        self.waker.clone()
    }

    fn run_command(&mut self, tx: &mut Tx, id: &str) -> bool {
        // The shell's own commands, as web's `useShellCommand` in the core.
        if id == "sidebar.focus" {
            crate::shell::sessions::cursor::start(self, tx);
            return true;
        }
        let found = halves_on(self)
            .flat_map(|(_, half)| half.commands.iter())
            .find(|command| command.id == id)
            .map(|command| command.run);
        found.map(|run| run(self, tx)).is_some()
    }
}

pub fn row_of(row: &crate::protocol::SessionSummary) -> SessionRow<'_> {
    SessionRow {
        id: row.id,
        title: row.title.as_deref(),
        cwd: row.cwd.as_deref(),
        busy: row.busy,
        parent: row.parent,
        mark: row.mark.as_deref(),
    }
}

impl State {
    fn open_row(&self) -> Option<&crate::protocol::SessionSummary> {
        let id = self.current?;
        self.rows.iter().find(|row| row.id == id)
    }
}

/// Whether `folder` is on. Off until the list is read: a half the server does not have would call actions that
/// are not there.
fn on(s: &State, folder: &str) -> bool {
    s.settings
        .extensions
        .rows
        .iter()
        .flatten()
        .any(|row| row.enabled && row.name == folder)
}

/// The halves of the folders that are on, in the folders' order.
fn halves_on(s: &State) -> impl Iterator<Item = (&'static str, &Half<State>)> + '_ {
    s.halves
        .iter()
        .filter(|(folder, _)| on(s, folder))
        .map(|(folder, half)| (*folder, half))
}

/// The status items of a place, each with its folder for a key: lower `order` first, the folder deciding among
/// equals.
pub fn status_items<'a>(s: &'a State, slot: &str) -> Vec<(&'static str, &'a StatusItem<State>)> {
    let mut found: Vec<_> = halves_on(s)
        .flat_map(|(folder, half)| half.status.iter().map(move |item| (folder, item)))
        .filter(|(_, item)| item.slot == slot)
        .collect();
    found.sort_by_key(|(_, item)| item.order);
    found
}

/// The items of a place drawn, keyed by place, folder and id.
pub fn status_views(s: &State, slot: &str, layer: &mut Vec<El>) -> Vec<El> {
    status_items(s, slot)
        .into_iter()
        .filter_map(|(folder, item)| {
            // A wrapper takes the key: the item's own may anchor its popover.
            (item.view)(s, layer).map(|drawn| {
                row()
                    .key(format!("status-bar/{slot}/{folder}:{}", item.id))
                    .child(drawn)
            })
        })
        .collect()
}

/// The controls of the composer's row, keyed by folder and id.
pub fn composer_views(s: &State, layer: &mut Vec<El>) -> Vec<El> {
    halves_on(s)
        .flat_map(|(folder, half)| half.composer.iter().map(move |item| (folder, item)))
        .filter_map(|(folder, item)| {
            (item.view)(s, layer).map(|drawn| {
                row()
                    .key(format!("composer/{folder}:{}", item.id))
                    .child(drawn)
            })
        })
        .collect()
}

/// The items of a session's menu from the folders that are on.
pub fn session_menu(s: &State) -> impl Iterator<Item = (&'static str, &SessionMenuItem<State>)> {
    halves_on(s).flat_map(|(folder, half)| half.session_menu.iter().map(move |item| (folder, item)))
}

/// The marks of a session's row, keyed by session, folder and id.
pub fn session_row(s: &State, session: &SessionRow<'_>) -> Vec<El> {
    halves_on(s)
        .flat_map(|(folder, half)| half.session_row.iter().map(move |item| (folder, item)))
        .filter_map(|(folder, item)| {
            (item.view)(s, session).map(|drawn| {
                row()
                    .key(format!("row/{}/{folder}:{}", session.id, item.id))
                    .min_w(0.0)
                    .shrink()
                    .child(drawn)
            })
        })
        .collect()
}

/// What the rows' marks read, for the list's version.
pub fn session_row_version(s: &State) -> Vec<u64> {
    halves_on(s)
        .flat_map(|(_, half)| half.session_row.iter())
        .map(|item| (item.version)(s))
        .collect()
}

/// The list's filters' controls, keyed by folder and id.
pub fn session_filters(s: &State) -> Vec<El> {
    halves_on(s)
        .flat_map(|(folder, half)| half.session_filter.iter().map(move |item| (folder, item)))
        .filter_map(|(folder, item)| {
            (item.view)(s).map(|drawn| {
                row()
                    .key(format!("session-filter/{folder}:{}", item.id))
                    .child(drawn)
            })
        })
        .collect()
}

/// What the list's filters open, at the window's root.
pub fn session_filter_overlays(s: &State, layer: &mut Vec<El>) {
    for item in halves_on(s).flat_map(|(_, half)| half.session_filter.iter()) {
        (item.overlay)(s, layer);
    }
}

/// The sessions every filter that filters keeps, sorted; `None` while none does.
pub fn session_kept(s: &State) -> Option<Vec<u64>> {
    halves_on(s)
        .flat_map(|(_, half)| half.session_filter.iter())
        .filter_map(|item| (item.kept)(s))
        .map(|mut ids| {
            ids.sort_unstable();
            ids.dedup();
            ids
        })
        .reduce(|kept, ids| {
            kept.into_iter()
                .filter(|id| ids.binary_search(id).is_ok())
                .collect()
        })
}

/// How a folder that is on draws `tool`'s calls; the first folder wins.
pub fn tool_view(s: &State, tool: &str) -> Option<ToolView<State>> {
    halves_on(s)
        .flat_map(|(_, half)| half.tool_views.iter())
        .find(|view| view.tool == tool)
        .copied()
}

/// The icon a folder that is on gives `tool`'s mark; the first folder wins.
pub fn tool_icon(s: &State, tool: &str) -> Option<&'static Icon> {
    halves_on(s)
        .flat_map(|(_, half)| half.tool_icons.iter())
        .find(|each| each.tool == tool)
        .map(|each| each.icon)
}

/// `folder`'s details page, whether or not it is on: web shows it for a folder that is off too.
pub fn details(s: &State, folder: &str) -> Option<fn(&State, &DetailsCx) -> El> {
    s.halves
        .iter()
        .find(|(name, _)| *name == folder)
        .and_then(|(_, half)| half.details)
}

/// The Settings sheet's sections from the folders that are on, each under its title.
pub fn settings_sections(s: &State) -> Vec<(&'static str, El)> {
    halves_on(s)
        .flat_map(|(folder, half)| half.settings.iter().map(move |section| (folder, section)))
        .filter_map(|(folder, section)| {
            (section.view)(s).map(|drawn| {
                (
                    section.title,
                    drawn.key(format!("settings/{folder}:{}", section.id)),
                )
            })
        })
        .collect()
}

/// The new-session options of the folders that are on, each with its folder.
pub fn new_session(s: &State) -> impl Iterator<Item = (&'static str, &NewSessionOption<State>)> {
    halves_on(s)
        .flat_map(|(folder, half)| half.new_session.iter().map(move |option| (folder, option)))
}

/// The halves' layers over the whole window.
pub fn overlays(s: &State) -> Option<El> {
    let mut layer = Vec::new();
    for overlay in halves_on(s).filter_map(|(_, half)| half.overlay) {
        overlay(s, &mut layer);
    }
    (!layer.is_empty()).then(|| {
        el().key("extensions-layer")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .children(layer)
    })
}

/// The page the folder in front shows in place of the transcript and composer, while it is on.
pub fn page(s: &State, cx: &PageCx, layer: &mut Vec<El>) -> Option<El> {
    halves_on(s)
        .filter(|(folder, _)| s.front_page() == Some(*folder))
        .find_map(|(folder, half)| Some(half.page?(s, cx, layer)?.key(format!("page/{folder}"))))
}

/// Hands every key to the halves that are on before the focused element sees it, until one takes it.
pub fn key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let handlers: Vec<_> = halves_on(s).filter_map(|(_, half)| half.key).collect();
    handlers.into_iter().any(|handler| handler(s, ev, tx))
}

/// The items of a folder's header, keyed by folder, item and path.
pub fn folder_items(s: &State, cwd: &str) -> Vec<El> {
    halves_on(s)
        .flat_map(|(folder, half)| half.folder_items.iter().map(move |item| (folder, item)))
        .filter_map(|(folder, item)| {
            (item.view)(s, cwd).map(|drawn| {
                row()
                    .key(format!("folder/{cwd}/{folder}:{}", item.id))
                    .child(drawn)
            })
        })
        .collect()
}

/// What the folders' header items read, for the list's version.
pub fn folder_items_version(s: &State) -> Vec<u64> {
    halves_on(s)
        .flat_map(|(_, half)| half.folder_items.iter())
        .map(|item| (item.version)(s))
        .collect()
}

/// The items of a folder's menu from the folders that are on.
pub fn folder_menu(s: &State) -> impl Iterator<Item = (&'static str, &FolderMenuItem<State>)> {
    halves_on(s).flat_map(|(folder, half)| half.folder_menu.iter().map(move |item| (folder, item)))
}

/// The home page's sections from the folders that are on, keyed by folder and id.
pub fn home(s: &State) -> Vec<El> {
    halves_on(s)
        .flat_map(|(folder, half)| half.home.iter().map(move |section| (folder, section)))
        .filter_map(|(folder, section)| {
            (section.view)(s).map(|drawn| drawn.key(format!("home/{folder}:{}", section.id)))
        })
        .collect()
}

/// Hands what the input method composed to the halves that are on, until one takes it.
pub fn ime(s: &mut State, ime: &Ime, tx: &mut Tx) -> bool {
    let handlers: Vec<_> = halves_on(s).filter_map(|(_, half)| half.ime).collect();
    handlers.into_iter().any(|handler| handler(s, ime, tx))
}

/// Runs the polls of the halves that are on.
pub fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let polls: Vec<_> = halves_on(s).filter_map(|(_, half)| half.poll).collect();
    let mut changed = false;
    for poll in polls {
        changed |= poll(s, tx);
    }
    changed
}

#[cfg(test)]
mod tests {
    use pi_durable_agent_native_sdk::{Page, StatusItem};
    use rune::text;

    use super::*;
    use crate::prefs::Prefs;
    use crate::protocol::ExtensionInfo;

    fn listed(enabled: bool) -> State {
        let mut s = State::with(Prefs::memory());
        s.halves = vec![(
            "auto-session-name",
            Half {
                status: vec![
                    StatusItem {
                        id: "late",
                        slot: "end",
                        order: 1,
                        view: |_, _| Some(text("late")),
                    },
                    StatusItem {
                        id: "early",
                        slot: "end",
                        order: -1,
                        view: |_, _| None,
                    },
                ],
                ..Half::default()
            },
        )];
        s.settings.extensions.rows = Some(vec![ExtensionInfo {
            name: "auto-session-name".to_owned(),
            title: "Auto session name".to_owned(),
            description: String::new(),
            toggle: true,
            enabled,
            installed: enabled,
            error: None,
        }]);
        s
    }

    fn ids(s: &State, slot: &str) -> Vec<&'static str> {
        status_items(s, slot)
            .into_iter()
            .map(|(_, item)| item.id)
            .collect()
    }

    #[test]
    fn a_folder_draws_its_items_only_while_the_list_says_it_is_on() {
        let none: [&str; 0] = [];
        let mut unread = listed(true);
        unread.settings.extensions.rows = None;
        assert_eq!(ids(&unread, "end"), none);
        assert_eq!(ids(&listed(false), "end"), none);
        assert_eq!(ids(&listed(true), "end"), ["early", "late"]);
        assert_eq!(ids(&listed(true), "start"), none);
    }

    #[test]
    fn only_the_page_in_front_is_drawn_though_another_half_has_one_open() {
        let half = |page: Page<State>| Half {
            page: Some(page),
            ..Half::default()
        };
        let mut s = State::with(Prefs::memory());
        // Both pages are open; the terminal's alone puts an overlay in the layer, to tell them apart.
        s.halves = vec![
            ("git-history", half(|_, _, _| Some(el()))),
            (
                "terminal",
                half(|_, _, layer| {
                    layer.push(el());
                    Some(el())
                }),
            ),
        ];
        s.settings.extensions.rows = Some(
            ["git-history", "terminal"]
                .map(|name| ExtensionInfo {
                    name: name.to_owned(),
                    title: name.to_owned(),
                    description: String::new(),
                    toggle: false,
                    enabled: true,
                    installed: true,
                    error: None,
                })
                .to_vec(),
        );
        let overlays = |s: &State| {
            let mut layer = Vec::new();
            page(s, &PageCx { touch: false }, &mut layer).map(|_| layer.len())
        };
        assert_eq!(overlays(&s), None);
        s.bring_page("terminal");
        assert_eq!(overlays(&s), Some(1));
        s.bring_page("git-history");
        assert_eq!(overlays(&s), Some(0));
    }
}
