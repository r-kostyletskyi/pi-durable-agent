//! What an extension's native half (`extensions/<name>/native/`) builds against. A half exports
//! `pub fn half<S: Host>() -> Half<S>`; `native/build.rs` calls it for the app's state, and the app draws
//! what it returns only while the server says its folder is on. A half's views and handlers are generic over
//! `S`, so Rune's and `rune-kit`'s typed handlers (`Fn(&mut S, &mut Tx)`) work as they do in the app.

pub mod alert;
pub mod code;
pub mod command;
pub mod diff;
pub mod format;
pub mod icon_button;
pub mod popover;
pub mod progress;
pub mod session_switch;
pub mod spinner;
pub mod switch;
pub mod text_button;
pub mod theme;

pub use rune;
pub use rune_kit;
pub use serde_json;

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::ops::Range;

use rune::{El, Icon, Ime, KeyEvent, Tx, Waker};
use serde_json::Value;

/// What the app hands a half: everything a half reads or changes goes through it.
pub trait Host: 'static {
    fn theme(&self) -> &theme::Theme;
    /// The open session; `None` on the home page.
    fn session(&self) -> Option<u64>;
    /// Whether the open session's run is going.
    fn busy(&self) -> bool;
    /// The open session's folder and model, as its row says them.
    fn cwd(&self) -> Option<&str>;
    fn model(&self) -> Option<&str>;
    /// Moves when an extension says the open session changed in a way its entries do not show.
    fn revision(&self) -> u64;
    /// Says `text` where the app says its own notices (web's `toast`).
    fn toast(&mut self, tx: &mut Tx, tone: Tone, text: String);
    /// Says a failure (web's `toast.error`).
    fn notify(&mut self, tx: &mut Tx, text: String) {
        self.toast(tx, Tone::Error, text);
    }
    /// Opens `session`, as a press on its row does.
    fn open_session(&mut self, session: u64);
    /// A setting kept on this device, as web keeps one in `localStorage`. A half names its keys
    /// `extension.<folder>.<name>`.
    fn pref(&self, key: &str) -> Option<String>;
    fn set_pref(&self, key: &str, value: String);
    /// The wall clock, Unix milliseconds, as of the app's last poll.
    fn now(&self) -> f64;
    /// Every session, unfiltered: the sidebar leaves out those started from another session.
    fn sessions(&self) -> Vec<SessionRow<'_>>;
    /// The folder the new-session picker has picked so far, while it is open.
    fn picker(&self) -> Option<String>;
    /// Whether the Settings sheet is open: a section reads what it shows each time it opens, as web's does.
    fn settings_open(&self) -> bool;
    /// Whether the window is in front: the person is using this device.
    fn window_focused(&self) -> bool;
    /// The folder whose details page is on screen.
    fn details_open(&self) -> Option<&str>;
    /// Adds `text` to `session`'s draft, a blank line after what is there (web's `appendComposerDraft`).
    fn append_draft(&mut self, session: u64, text: &str);
    /// The open session's draft and its selection in bytes (web's composer `field`); `None` on the home page.
    fn draft(&self) -> Option<(&str, Range<usize>)>;
    /// Replaces the open session's draft as one undo step, the caret at byte `caret` (web's composer `setText`).
    fn set_draft(&mut self, text: String, caret: usize);
    /// Says that `session` did something, as a toast whose press opens it (web's `showSessionAlert`).
    fn alert_session(&mut self, tx: &mut Tx, session: u64, title: String, description: String);
    /// The halves' own state, one value per type.
    fn store(&self) -> &Store;
    fn store_mut(&mut self) -> &mut Store;
    /// The server's actions, to call from a background thread.
    fn actions(&self) -> Actions;
    /// Wakes the app's `poll` from another thread; `None` in a test.
    fn waker(&self) -> Option<Waker>;
    /// Runs a half's command by its id (web's `runShellCommand`); false when no folder that is on has it.
    fn run_command(&mut self, tx: &mut Tx, id: &str) -> bool;
    /// The folder whose page is in front: only its page is drawn, as web has one `route.page`.
    fn front_page(&self) -> Option<&'static str> {
        self.store().get::<FrontPage>().and_then(|front| front.0)
    }
    /// Puts `folder`'s page in front as it opens; a half whose page is open but not in front closes it.
    fn bring_page(&mut self, folder: &'static str) {
        self.store_mut().get_mut::<FrontPage>().0 = Some(folder);
    }
}

#[derive(Default)]
struct FrontPage(Option<&'static str>);

/// The start of the key of an element that keeps every key while it has the keyboard but a shortcut's prefix and
/// the key after it (web's `data-own-keys` keeps the prefix too): a terminal's screen.
pub const OWN_KEYS: &str = "own-keys/";

/// A toast's kind (web's `toast.error`, `toast.warning`, `toast.success`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Error,
    Warn,
    Success,
}

/// The halves' state: each half keeps its own type here, so two halves cannot reach each other's.
#[derive(Default)]
pub struct Store(HashMap<TypeId, Box<dyn Any>>);

impl Store {
    pub fn get<T: 'static>(&self) -> Option<&T> {
        self.0
            .get(&TypeId::of::<T>())
            .and_then(|value| value.downcast_ref())
    }

    /// The value of `T`, made with `T::default()` the first time.
    pub fn get_mut<T: Default + 'static>(&mut self) -> &mut T {
        let value = self
            .0
            .entry(TypeId::of::<T>())
            .or_insert_with(|| Box::new(T::default()));
        match value.downcast_mut() {
            Some(value) => value,
            None => unreachable!("a value is kept under its own type's id"),
        }
    }
}

/// `POST /api/extensions/:extension/actions/:name` with `{ session, args }`: the answer's `result`, or the
/// server's `error`.
pub type ActionCall = fn(&str, &str, &str, Option<u64>, &Value) -> Result<Value, String>;

/// The server's actions, as web's `callAction`: `Send`, so a half calls them off the UI thread.
#[derive(Clone)]
pub struct Actions {
    pub server: String,
    pub call: ActionCall,
}

impl Actions {
    pub fn call(
        &self,
        extension: &str,
        name: &str,
        session: Option<u64>,
        args: &Value,
    ) -> Result<Value, String> {
        (self.call)(&self.server, extension, name, session, args)
    }
}

/// A page as a half draws it: overlays go to the layer, `None` while it shows none.
pub type Page<S> = fn(&S, &PageCx, &mut Vec<El>) -> Option<El>;

/// What a page is drawn for.
pub struct PageCx {
    /// A finger, not a mouse, drives the window (`Cx::touch_controls`).
    pub touch: bool,
}

/// What one half adds to the app.
pub struct Half<S> {
    pub status: Vec<StatusItem<S>>,
    pub composer: Vec<ComposerItem<S>>,
    pub session_menu: Vec<SessionMenuItem<S>>,
    /// Marks on a session row, between its title and its age (web's `sessionRow`).
    pub session_row: Vec<SessionRowItem<S>>,
    /// Filters of the session list, in its header before the archive button (web's `sessionFilter`).
    pub session_filter: Vec<SessionFilter<S>>,
    pub settings: Vec<SettingsSection<S>>,
    pub new_session: Vec<NewSessionOption<S>>,
    pub tool_views: Vec<ToolView<S>>,
    pub tool_icons: Vec<ToolIcon>,
    /// Its page in the Extensions dialog (web's `details.tsx`), also shown while the folder is off.
    pub details: Option<fn(&S, &DetailsCx) -> El>,
    /// What it draws over the whole window, a dialog for instance: a layer an item pushes is laid out inside
    /// the item's place.
    pub overlay: Option<fn(&S, &mut Vec<El>)>,
    /// Runs on each of the app's polls while the folder is on: starts reads, takes their answers. True when
    /// what the half shows changed.
    pub poll: Option<fn(&mut S, &mut Tx) -> bool>,
    /// The open session's page in place of its transcript and composer (web's `pages`, opened by a header item);
    /// `None` while the half shows none. Overlays go to the layer. Drawn only while `Host::front_page` is its
    /// folder.
    pub page: Option<Page<S>>,
    /// What the input method composes for a caret the half draws itself (`El::ime_cursor`): true when it took it.
    pub ime: Option<fn(&mut S, &Ime, &mut Tx) -> bool>,
    /// Every key before the focused element sees it (`App::on_key_capture`): true when the half took it.
    pub key: Option<fn(&mut S, &KeyEvent, &mut Tx) -> bool>,
    /// Commands a shortcut runs by id, `extension.<folder>.<name>` (web's `useShellCommand`).
    pub commands: Vec<Command<S>>,
    /// Items on a folder's header in the session list (web's `folderItems`).
    pub folder_items: Vec<FolderItem<S>>,
    /// Items of a folder's menu, under its New session (web's `folderMenu`).
    pub folder_menu: Vec<FolderMenuItem<S>>,
    /// Sections of the home page, under its groups (web's `home`).
    pub home: Vec<HomeSection<S>>,
}

/// A command a shortcut runs.
pub struct Command<S> {
    pub id: &'static str,
    pub run: fn(&mut S, &mut Tx),
}

/// An item on a folder's header. The list is kept while nothing it reads changes, so `version` says what the item
/// reads: the list is built again when it moves.
pub struct FolderItem<S> {
    pub id: &'static str,
    /// The folder's path; `None` draws nothing.
    pub view: fn(&S, &str) -> Option<El>,
    pub version: fn(&S) -> u64,
}

/// An item of a folder's menu.
pub struct FolderMenuItem<S> {
    pub id: &'static str,
    pub label: &'static str,
    pub icon: &'static Icon,
    /// Runs for the folder's path; a failure is the half's to say.
    pub run: fn(&mut S, &mut Tx, &str),
}

/// A section of the home page.
pub struct HomeSection<S> {
    pub id: &'static str,
    /// `None` draws no section.
    pub view: fn(&S) -> Option<El>,
}

impl<S> Default for Half<S> {
    fn default() -> Self {
        Self {
            status: Vec::new(),
            composer: Vec::new(),
            session_menu: Vec::new(),
            session_row: Vec::new(),
            session_filter: Vec::new(),
            settings: Vec::new(),
            new_session: Vec::new(),
            tool_views: Vec::new(),
            tool_icons: Vec::new(),
            details: None,
            overlay: None,
            poll: None,
            page: None,
            ime: None,
            key: None,
            commands: Vec::new(),
            folder_items: Vec::new(),
            folder_menu: Vec::new(),
            home: Vec::new(),
        }
    }
}

/// One item of a place of the status bar (web's `StatusItem`).
pub struct StatusItem<S> {
    pub id: &'static str,
    /// `start`, `center` or `end`, the places of a server field; `title`, the line under the conversation's title;
    /// `header`, the conversation header's end (web's header items).
    pub slot: &'static str,
    /// Lower first among the items of a place; the folder decides among equals. Web's unset is `0`.
    pub order: i32,
    /// The item, and its overlays (a popover) pushed to the layer; `None` draws nothing, as a web item that
    /// returns `null`.
    pub view: fn(&S, &mut Vec<El>) -> Option<El>,
}

/// A section of the Settings sheet, under the extensions' switches (web's `settings`).
pub struct SettingsSection<S> {
    pub id: &'static str,
    pub title: &'static str,
    /// `None` draws no section, as a web section that returns `null`.
    pub view: fn(&S) -> Option<El>,
}

/// Where a new session starts, worked out off the UI thread on Open from the folder picked so far: the folder
/// to start in, or why it cannot.
pub type Place = Box<dyn FnOnce(&Actions, &str) -> Result<String, String> + Send>;

/// The folders among a list's that an option keeps out of the picker.
pub type Omit = fn(&Actions, &[String]) -> Result<Vec<String>, String>;

/// What a new-session option is drawn for.
pub struct PickerCx<'a> {
    /// The folder picked so far; `None` while the list is still being read.
    pub cwd: Option<&'a str>,
    /// Why this option cannot go ahead: its own `blocked`, or what its `place` said last time.
    pub refused: Option<&'a str>,
    /// A window under web's `sm`: room an option keeps for a field it has not shown yet costs a line there.
    pub narrow: bool,
}

/// An option in the new-session folder picker, above its footer (web's `newSession`). What it collected lives
/// in the half's own state; `Host::picker` says which folder it is for, and `None` once the picker closes.
pub struct NewSessionOption<S> {
    pub id: &'static str,
    pub view: fn(&S, &PickerCx<'_>, &mut Vec<El>) -> El,
    /// Why Open cannot go ahead with what it collected; `None` when it can. Open waits while it says one.
    pub blocked: fn(&S) -> Option<String>,
    /// The folders among these the picker leaves out of its lists, worked out off the UI thread.
    pub omit: Option<Omit>,
    /// What to do on Open; `None` when it collected nothing and the folder as picked is the one.
    pub place: fn(&S) -> Option<Place>,
}

/// What a details page is drawn for (web's `ExtensionDetailsProps`).
pub struct DetailsCx {
    pub enabled: bool,
    pub installed: bool,
}

/// A control in the composer's row, beside Stop (web's `composer`).
pub struct ComposerItem<S> {
    pub id: &'static str,
    pub view: fn(&S, &mut Vec<El>) -> Option<El>,
}

/// One session of the list, as far as a half reads it (web's `SessionSummary`).
#[derive(Clone, Copy)]
pub struct SessionRow<'a> {
    pub id: u64,
    pub title: Option<&'a str>,
    pub cwd: Option<&'a str>,
    /// Its own run is going.
    pub busy: bool,
    /// The session this one was started from, when something other than a person started it.
    pub parent: Option<u64>,
    /// What an extension that holds the session says instead of the working pulse.
    pub mark: Option<&'a str>,
}

/// An item of a session's menu, above the app's own (web's `sessionMenu`).
pub struct SessionMenuItem<S> {
    pub id: &'static str,
    pub label: fn(&SessionRow<'_>) -> String,
    pub icon: fn(&SessionRow<'_>) -> &'static Icon,
    /// Runs for the session; a failure is the half's to say.
    pub run: fn(&mut S, &mut Tx, u64),
    /// The rows of a submenu the item opens instead of running, built for the session.
    pub submenu: Option<fn(&S, u64) -> Vec<rune_kit::MenuEntry>>,
}

/// A mark on a session row. The list is kept while nothing it reads changes, so `version` says what the mark
/// reads: the list is built again when it moves.
pub struct SessionRowItem<S> {
    pub id: &'static str,
    /// `None` draws nothing.
    pub view: fn(&S, &SessionRow<'_>) -> Option<El>,
    pub version: fn(&S) -> u64,
}

/// A filter of the session list: its control, and the sessions it keeps.
pub struct SessionFilter<S> {
    pub id: &'static str,
    /// The control; `None` draws nothing. The list's pane clips, so a menu it opens is only its anchor here
    /// (`Menu::build_trigger`) and the menu itself is `overlay`.
    pub view: fn(&S) -> Option<El>,
    /// What the control opens, at the window's root (`Menu::build_overlay`).
    pub overlay: fn(&S, &mut Vec<El>),
    /// The ids of the sessions the list keeps; `None` keeps them all.
    pub kept: fn(&S) -> Option<Vec<u64>>,
}

/// The app's parts a tool view draws with.
pub struct ToolCx<'a> {
    /// The step's key: what a half's memo and keys inside it are scoped by.
    pub key: &'a str,
    /// Web's `CodeBlock`: `(code, lang)`, highlighted, under a header with the language and a copy button.
    pub code_block: &'a dyn Fn(&str, &str) -> El,
    /// The same frame around a body the half drew (`code::view`): `(title, what Copy copies, body)`.
    pub framed: &'a dyn Fn(&str, &str, El) -> El,
}

/// How one tool's call is drawn (web's `toolViews`).
pub struct ToolView<S> {
    pub tool: &'static str,
    /// The call's arguments, drawn in place of their JSON; `None` keeps the JSON.
    pub args: fn(&S, &ToolCx<'_>, &Value) -> Option<El>,
}

impl<S> Clone for ToolView<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for ToolView<S> {}

/// The icon of one tool's mark on the timeline, once its call is done (web's `tools`). A core tool keeps its own.
#[derive(Clone, Copy)]
pub struct ToolIcon {
    pub tool: &'static str,
    pub icon: &'static Icon,
}
