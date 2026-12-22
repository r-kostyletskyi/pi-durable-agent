//! The app's one state: what the shell, the transcript and the composer each read and handlers change.

use pi_durable_agent_native_sdk::{Half, Store};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, Sender, channel};

use crate::api::Servers;
use crate::composer::attachments::Files;
use crate::composer::completion::Completion;
use crate::composer::model_menu::Picker;
use crate::composer::notice::Notice;
use crate::composer::send_modes::SendMode;
use crate::composer::{self, Drafts, Sent, Walk};
use crate::conversation::Conversation;
use crate::diff::DiffLayout;
use crate::images::Images;
use crate::prefs::Prefs;
use crate::protocol::{
    ClientHistory, ClientQueued, CommandStatus, Models, SessionSummary, SkillInfo,
};
use crate::quote::Quotes;
use crate::shell::folder_picker::FolderPicker;
use crate::shell::{Sessions, Settings, Shell};
use crate::stream::Frame;
use crate::theme::Theme;
use crate::transcript::selection_quote::Picked;
use crate::ui::code_block::Copied;
use crate::ui::lightbox::Lightbox;
use crate::width::Width;
use rune::machine::Attempt;
use rune::{Latest, TextEdit, Waker};
use rune_kit::diff::DiffState;
use rune_kit::{ImageZoom, MenuState};

pub enum Status {
    Loading,
    Ready,
    Failed(String),
}

pub struct State {
    pub theme: Theme,
    pub prefs: Prefs,
    /// The two servers, and the one the streams and sends use.
    pub servers: Servers,
    pub rows: Rows,
    pub status: Status,
    /// The open session, by id: rows come and go under it.
    pub current: Option<u64>,
    /// The session of the last run, opened once the first list shows it still exists.
    pub restore: Option<u64>,
    /// The session opened last, in this run or the one before: where a new session's folder is asked from.
    pub last_session: Option<u64>,
    /// Whether the session-list stream is up: web's `connected`, which the status bar's word comes from.
    pub connected: bool,
    /// The frame around the conversation: drawer, sidebar, status bar and settings.
    pub shell: Shell,
    /// What the settings sheet and its dialogs hold: the extensions, the server's addresses.
    pub settings: Settings,
    /// The session list's own: its layout, search, menus and the actions on a session.
    pub sessions: Sessions,
    /// New session: pick a folder.
    pub folder_picker: FolderPicker,
    /// The open session's transcript, fed by its event stream.
    pub conversation: Conversation,
    /// The transcript's width and height, as its scroll viewport last reported them.
    pub viewport: (f32, f32),
    /// The page of older entries asked for, with the attempt that asked.
    pub older: Latest<(Attempt, Result<ClientHistory, String>)>,
    /// The folds the reader opened, by key: groups, thoughts, compaction summaries. Keys name the
    /// open session's turns, so they are dropped when another session opens.
    pub opened: HashSet<String>,
    /// How an edit's diff is laid out, from the prefs.
    pub diff_layout: DiffLayout,
    /// How wide the transcript's text and the composer stay, from the prefs.
    pub width: Width,
    /// The cards of the edits the reader has opened, by the result entry that holds the diff: what
    /// `DiffView` draws from.
    pub diffs: HashMap<u64, DiffState>,
    /// Edits opened before their result came, by call id, with the path they edit.
    pub awaiting: HashMap<String, Option<String>>,
    /// The pictures the transcript shows, fetched and decoded off the UI thread, a bounded number kept.
    pub images: Images,
    /// The picture open full size, and how it is zoomed.
    pub lightbox: Option<Lightbox>,
    pub zoom: ImageZoom,
    /// Words quoted from answers, waiting above each session's composer.
    pub quotes: Quotes,
    /// Words selected in an answer now, offered to quote.
    pub picked: Option<Picked>,
    /// The copy button pressed last, until its check mark goes.
    pub copied: Option<Copied>,
    /// Unix milliseconds, as the clocks of a run that goes on show it; ticks once a second while busy.
    pub now: f64,
    /// Unix milliseconds when the window's clock (`Tx::clock`) read 0, so `now` is the epoch plus the clock.
    pub epoch: f64,
    /// Set to stop the open session's stream.
    pub stream: Option<Arc<AtomicBool>>,
    /// Set to stop the session list's stream.
    pub list_stream: Option<Arc<AtomicBool>>,
    /// Frames from the streams: a session's frame from a stream already stopped is dropped.
    pub inbox: Receiver<Frame>,
    pub outbox: Sender<Frame>,
    /// Wakes `poll` from another thread; absent in a headless test, which then opens no stream.
    pub waker: Option<Waker>,
    /// The extensions' native halves, by folder, and the state they keep.
    pub halves: Vec<(&'static str, Half<State>)>,
    pub store: Store,
    /// What is being typed to the open session; the sessions left keep theirs in `drafts`.
    pub draft: TextEdit,
    pub drafts: Drafts,
    /// How the next message joins a run that is going; it matters only while one is.
    pub mode: SendMode,
    /// Whether the menu of modes is open.
    pub modes_menu: MenuState,
    /// The attach button's menu, photo library or files: only iOS has a photo picker (`Tx::pick_photos`), so
    /// elsewhere it is `None` and the button opens the file picker at once.
    pub attach_menu: Option<MenuState>,
    /// Files waiting to go with each session's next message.
    pub files: Files,
    /// Where ArrowUp has walked in the open session's sent messages.
    pub walk: Option<Walk>,
    /// The queued message opened to read in full, by id: one at a time.
    pub queue_open: Option<u64>,
    /// What the composer says outside the transcript, for a few seconds.
    pub notice: Option<Notice>,
    /// Files are being dragged over the window.
    pub dropping: bool,
    /// The answer to the last send: what it carried.
    pub sent: Latest<Result<Sent, String>>,
    /// The answer to the last Stop, apart from `sent` so neither takes the other's: the session and what it took
    /// back from the queue.
    pub stopped: Latest<Result<(u64, Vec<ClientQueued>), String>>,
    /// What `/` and `@` offer in the open session, and where the mark is; its lists come from the server.
    pub completion: Completion,
    pub skills: Latest<(u64, Result<Vec<SkillInfo>, String>)>,
    pub project_files: Latest<(u64, Result<Vec<String>, String>)>,
    /// The model picker, and the answers it waits for: the models, and the rows after a change of model.
    pub picker: Picker,
    pub models: Latest<Result<Models, String>>,
    pub agent: Latest<Result<Vec<SessionSummary>, String>>,
    /// The answers to `/compact` and to `/new`.
    pub commanded: Latest<Result<CommandStatus, String>>,
    pub created: Latest<Result<u64, String>>,
    /// What was sent to each session, for ArrowUp: its own file, `history.json`.
    pub history: composer::History,
    /// Why the last send or stop failed; cleared by the next send.
    pub composer_error: Option<String>,
}

impl State {
    pub fn new() -> Self {
        Self::with(Prefs::open())
    }

    /// A headless test passes `Prefs::memory()`, so it never reads or writes the real file.
    pub fn with(prefs: Prefs) -> Self {
        let (outbox, inbox) = channel();
        let history = composer::History::new(prefs.sibling("history.json"));
        let shell = Shell::new(&prefs);
        let counts = prefs.folder_shown();
        Self {
            theme: Theme::new(prefs.flavour()),
            // A test never reaches a real server: nothing listens on the discard port, and one that needs a server
            // sets its own.
            servers: if cfg!(test) {
                Servers::new("http://127.0.0.1:9", None)
            } else {
                Servers::from_prefs(&prefs)
            },
            restore: prefs.last_session(),
            last_session: prefs.last_session(),
            diff_layout: prefs.diff_layout(),
            width: prefs.width(),
            prefs,
            rows: Rows::default(),
            status: Status::Loading,
            current: None,
            connected: false,
            shell,
            settings: Settings::default(),
            sessions: Sessions::new(counts),
            folder_picker: FolderPicker::default(),
            conversation: Conversation::default(),
            viewport: (0.0, 0.0),
            diffs: HashMap::new(),
            awaiting: HashMap::new(),
            images: Images::new(),
            lightbox: None,
            zoom: ImageZoom::new(),
            quotes: Quotes::default(),
            picked: None,
            copied: None,
            older: Latest::default(),
            opened: HashSet::new(),
            now: unix_ms(),
            epoch: unix_ms(),
            stream: None,
            list_stream: None,
            inbox,
            outbox,
            waker: None,
            halves: crate::extensions::halves(),
            store: Store::default(),
            draft: TextEdit::default(),
            drafts: Drafts::default(),
            mode: SendMode::default(),
            modes_menu: MenuState::default(),
            attach_menu: cfg!(target_os = "ios").then(MenuState::default),
            files: Files::default(),
            walk: None,
            queue_open: None,
            notice: None,
            dropping: false,
            sent: Latest::default(),
            stopped: Latest::default(),
            completion: Completion::default(),
            skills: Latest::default(),
            project_files: Latest::default(),
            picker: Picker::default(),
            models: Latest::default(),
            agent: Latest::default(),
            commanded: Latest::default(),
            created: Latest::default(),
            history,
            composer_error: None,
        }
    }
}

pub fn unix_ms() -> f64 {
    rune::time::system_now()
        .duration_since(rune::time::UNIX_EPOCH)
        .map_or(0.0, |since| since.as_secs_f64() * 1000.0)
}

/// The session list, and how many times it was edited: what the sidebar's `memo` is versioned by, so a frame does
/// not hash every row to find out. Only `edit` hands the list out to change, so no edit goes uncounted.
#[derive(Default)]
pub struct Rows {
    list: Vec<SessionSummary>,
    edits: u64,
}

impl Rows {
    pub fn edit(&mut self) -> &mut Vec<SessionSummary> {
        self.edits += 1;
        &mut self.list
    }

    pub fn edits(&self) -> u64 {
        self.edits
    }
}

impl std::ops::Deref for Rows {
    type Target = [SessionSummary];

    fn deref(&self) -> &[SessionSummary] {
        &self.list
    }
}
