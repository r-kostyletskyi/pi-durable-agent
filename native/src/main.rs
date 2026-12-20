//! The native client: the server's live session list beside the conversation, as the web shell lays
//! them out.
//! `cargo run` opens it; `cargo run -- --snap target/window.png --scene sample` renders it headless
//! (`--size 390x844` for a phone's width, `--scene drawer` for its open session list).

#![forbid(unsafe_code)]

mod api;
mod composer;
mod conversation;
mod diff;
mod format;
mod fuzzy;
mod images;
mod paging;
mod persist;
mod prefs;
mod protocol;
mod quote;
mod scenes;
mod shell;
mod sse;
mod step_summary;
#[cfg(test)]
mod stub;
mod theme;
mod transcript;
mod turns;
mod ui;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use api::Servers;
use composer::attachments::Files;
use composer::completion::Completion;
use composer::model_menu::Picker;
use composer::notice::Notice;
use composer::send_modes::{self, SendMode};
use composer::{Drafts, Walk};
use conversation::Conversation;
use diff::DiffLayout;
use images::Images;
use prefs::Prefs;
use protocol::{
    ClientHistory, CommandStatus, Models, ServerEvent, SessionSummary, SessionsEvent, SkillInfo,
};
use quote::Quotes;
use rune::machine::Attempt;
use rune::{App, AppSpec, ColorScheme, Latest, TextEdit, Tx, WakeKey, Waker};
use rune_kit::diff::DiffState;
use rune_kit::{ImageZoom, MenuState};
use theme::Theme;
use transcript::selection_quote::Picked;
use ui::code_block::Copied;
use ui::lightbox::{self, Lightbox};

/// What the threads hand the UI thread: each stream frame tagged by the stream it came from, and the answers
/// of uploads and withdrawals, which name their session and are applied whichever session is open.
enum Frame {
    List(Result<SessionsEvent, String>),
    Session(u64, ServerEvent),
    Uploaded {
        session: u64,
        key: u64,
        result: Result<protocol::UploadedFile, composer::attachments::Failure>,
    },
    Withdrawn {
        session: u64,
        item: protocol::ClientQueued,
        edit: bool,
        answer: Result<String, String>,
    },
}

/// What a send that went through carried: the draft it was written as, the quotes in front of it, and the
/// files it went with (by their keys in the composer).
pub struct Sent {
    session: u64,
    written: String,
    quotes: Vec<String>,
    files: Vec<u64>,
}

enum Status {
    Loading,
    Ready,
    Failed(String),
}

struct State {
    theme: Theme,
    prefs: Prefs,
    /// The two servers, and the one the streams and sends use.
    servers: Servers,
    rows: Vec<SessionSummary>,
    status: Status,
    /// The open session, by id: rows come and go under it.
    current: Option<u64>,
    /// The session of the last run, opened once the first list shows it still exists.
    restore: Option<u64>,
    /// Whether the session list is open over the conversation, on a narrow window.
    drawer: bool,
    /// The open session's transcript, fed by its event stream.
    conversation: Conversation,
    /// The transcript's width and height, as its scroll viewport last reported them.
    viewport: (f32, f32),
    /// The page of older entries asked for, with the attempt that asked.
    older: Latest<(Attempt, Result<ClientHistory, String>)>,
    /// The folds the reader opened, by key: groups, thoughts, compaction summaries. Keys name the
    /// open session's turns, so they are dropped when another session opens.
    opened: HashSet<String>,
    /// How an edit's diff is laid out, from the prefs.
    diff_layout: DiffLayout,
    /// The cards of the edits the reader has opened, by the result entry that holds the diff: what
    /// `DiffView` draws from.
    diffs: HashMap<u64, DiffState>,
    /// Edits opened before their result came, by call id, with the path they edit.
    awaiting: HashMap<String, Option<String>>,
    /// The pictures the transcript shows, fetched and decoded off the UI thread, a bounded number kept.
    images: Images,
    /// The picture open full size, and how it is zoomed.
    lightbox: Option<Lightbox>,
    zoom: ImageZoom,
    /// Words quoted from answers, waiting above each session's composer.
    quotes: Quotes,
    /// Words selected in an answer now, offered to quote.
    picked: Option<Picked>,
    /// The copy button pressed last, until its check mark goes.
    copied: Option<Copied>,
    /// Unix milliseconds, as the clocks of a run that goes on show it; ticks once a second while busy.
    now: f64,
    /// Unix milliseconds when the window's clock (`Tx::clock`) read 0, so `now` is the epoch plus the clock.
    epoch: f64,
    /// Set to stop the open session's stream.
    stream: Option<Arc<AtomicBool>>,
    /// Frames from the streams: a session's frame from a stream already stopped is dropped.
    inbox: Receiver<Frame>,
    outbox: Sender<Frame>,
    /// Wakes `poll` from another thread; absent in a headless test, which then opens no stream.
    waker: Option<Waker>,
    /// What is being typed to the open session; the sessions left keep theirs in `drafts`.
    draft: TextEdit,
    drafts: Drafts,
    /// How the next message joins a run that is going; it matters only while one is.
    mode: SendMode,
    /// Whether the menu of modes is open.
    modes_menu: MenuState,
    /// Files waiting to go with each session's next message.
    files: Files,
    /// Where ArrowUp has walked in the open session's sent messages.
    walk: Option<Walk>,
    /// The queued message opened to read in full, by id: one at a time.
    queue_open: Option<u64>,
    /// What the composer says outside the transcript, for a few seconds.
    notice: Option<Notice>,
    /// Files are being dragged over the window.
    dropping: bool,
    /// The answer to the last send: what it carried.
    sent: Latest<Result<Sent, String>>,
    /// The answer to the last Stop, apart from `sent` so neither takes the other's.
    stopped: Latest<Result<(), String>>,
    /// What `/` and `@` offer in the open session, and where the mark is; its lists come from the server.
    completion: Completion,
    skills: Latest<(u64, Result<Vec<SkillInfo>, String>)>,
    project_files: Latest<(u64, Result<Vec<String>, String>)>,
    /// The model picker, and the answers it waits for: the models, and the rows after a change of model.
    picker: Picker,
    models: Latest<Result<Models, String>>,
    agent: Latest<Result<Vec<SessionSummary>, String>>,
    /// The answers to `/compact` and to `/new`.
    commanded: Latest<Result<CommandStatus, String>>,
    created: Latest<Result<u64, String>>,
    /// What was sent to each session, for ArrowUp: its own file, `history.json`.
    history: composer::History,
    /// Why the last send or stop failed; cleared by the next send.
    composer_error: Option<String>,
}

impl State {
    fn new() -> Self {
        Self::with(Prefs::open())
    }

    /// A headless test passes `Prefs::memory()`, so it never reads or writes the real file.
    fn with(prefs: Prefs) -> Self {
        let (outbox, inbox) = channel();
        let history = composer::History::new(prefs.sibling("history.json"));
        Self {
            theme: Theme::new(prefs.flavour()),
            servers: Servers::from_prefs(&prefs),
            restore: prefs.last_session(),
            diff_layout: prefs.diff_layout(),
            prefs,
            rows: Vec::new(),
            status: Status::Loading,
            current: None,
            drawer: false,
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
            inbox,
            outbox,
            waker: None,
            draft: TextEdit::default(),
            drafts: Drafts::default(),
            mode: SendMode::default(),
            modes_menu: MenuState::default(),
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

/// Opens a session: its transcript replaces the one on screen, from a stream of its own.
fn open(s: &mut State, id: u64) {
    s.drawer = false;
    if s.current == Some(id) {
        return;
    }
    composer::switch(&mut s.drafts, &mut s.draft, s.current, id);
    // Mode, menu, walk and opened message belong to the composer of a session, which web mounts anew.
    s.mode = SendMode::default();
    s.modes_menu.close();
    s.walk = None;
    s.queue_open = None;
    // The composer of web is mounted anew by a session: its lists are fetched again, its list is shut.
    s.completion = Completion::default();
    composer::model_menu::close(s);
    s.current = Some(id);
    s.prefs.set_last_session(id);
    s.conversation = Conversation::default();
    s.opened.clear();
    s.diffs.clear();
    s.awaiting.clear();
    s.lightbox = None;
    s.picked = None;
    s.copied = None;
    s.older.cancel();
    if let Some(stop) = s.stream.take() {
        stop.store(true, Ordering::Relaxed);
    }
    let Some(waker) = s.waker.clone() else { return };
    composer::completion::fetch(s, id);
    let stop = Arc::new(AtomicBool::new(false));
    s.stream = Some(stop.clone());
    let outbox = s.outbox.clone();
    api::follow(
        s.servers.clone(),
        format!("/api/events?session={id}"),
        stop,
        move |event: Result<ServerEvent, String>| {
            // A drop needs nothing here: the reconnect's `hello` brings the whole state back.
            if let Ok(event) = event
                && outbox.send(Frame::Session(id, event)).is_ok()
            {
                waker();
            }
        },
    );
}

/// Follows the session list for as long as the app runs.
fn follow_list(s: &mut State) {
    let Some(waker) = s.waker.clone() else { return };
    let outbox = s.outbox.clone();
    api::follow(
        s.servers.clone(),
        "/api/sessions/events".to_owned(),
        Arc::new(AtomicBool::new(false)),
        move |event| {
            if outbox.send(Frame::List(event)).is_ok() {
                waker();
            }
        },
    );
}

/// Wakes `poll` when a copy button's check mark is due to go.
const COPIED: WakeKey = WakeKey::new(2);

/// Wakes `poll` once a second while a run goes on, so the clocks the transcript shows tick.
const CLOCK: WakeKey = WakeKey::new(1);

fn unix_ms() -> f64 {
    rune::time::system_now()
        .duration_since(rune::time::UNIX_EPOCH)
        .map_or(0.0, |since| since.as_secs_f64() * 1000.0)
}

fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    let mut changed = answers(s, tx);
    changed |= composer::notice::expire(s, tx);
    // A picture that arrived is held under the bound, and the viewer can size the one it shows.
    s.images.trim();
    changed |= lightbox::sized(s);
    if s.lightbox.is_some() {
        changed |= s.zoom.poll(now, tx);
    }
    if let Some(copied) = &s.copied {
        if tx.clock() >= copied.until {
            s.copied = None;
            changed = true;
        } else {
            tx.wake_at_key(COPIED, copied.until);
        }
    }
    if s.conversation.live.busy {
        let now = s.epoch + tx.clock() * 1000.0;
        changed |= (now / 1000.0).floor() != (s.now / 1000.0).floor();
        s.now = now;
        tx.wake_after_key(CLOCK, Duration::from_secs(1));
    } else {
        tx.cancel_wake(CLOCK);
    }
    changed
}

/// Puts a fetched page of older entries in front of the transcript; false when it answered an
/// attempt no longer held, which changes nothing.
fn land(s: &mut State, tx: &mut Tx, attempt: Attempt, page: Result<ClientHistory, String>) -> bool {
    let Some(landed) = s.conversation.landed(attempt, page, tx.clock()) else {
        return false;
    };
    if let Some(row) = landed.keep {
        tx.keep_on_screen(row);
    }
    true
}

/// Takes what the background work answered: stream frames and sends.
fn answers(s: &mut State, tx: &mut Tx) -> bool {
    let mut changed = false;
    while let Ok(frame) = s.inbox.try_recv() {
        // Each frame says whether it changed what is on screen: an answer about a session that is not open,
        // or a chip taken out meanwhile, changes nothing.
        changed |= match frame {
            Frame::Session(session, event) if s.current == Some(session) => {
                s.conversation.apply(event);
                let busy = s.conversation.live.busy;
                s.mode = send_modes::settled(s.mode, busy);
                // The menu belongs to a run: it would pop open again on the next one.
                if !busy {
                    s.modes_menu.close();
                }
                true
            }
            Frame::Session(..) => false,
            Frame::Uploaded {
                session,
                key,
                result,
            } => s.files.settle(session, key, result) && s.current == Some(session),
            Frame::Withdrawn {
                session,
                item,
                edit,
                answer,
            } => composer::queued_actions::withdrawn(s, tx, session, &item, edit, &answer),
            Frame::List(Ok(event)) => {
                s.rows = protocol::with_sessions_event(std::mem::take(&mut s.rows), event);
                s.status = Status::Ready;
                if let Some(id) = s.restore.take()
                    && s.current.is_none()
                    && s.rows.iter().any(|row| row.id == id)
                {
                    open(s, id);
                }
                true
            }
            // Rows already shown stay while the stream reconnects; only an empty list says why.
            Frame::List(Err(error)) if s.rows.is_empty() => {
                s.status = Status::Failed(error);
                true
            }
            Frame::List(Err(_)) => false,
        };
    }
    changed |= ui::diff::arrived(s);
    if let Some((attempt, page)) = s.older.take() {
        changed |= land(s, tx, attempt, page);
    }
    if let Some(answer) = s.sent.take() {
        match answer {
            Ok(sent) => composer::sent(s, sent),
            Err(error) => s.composer_error = Some(error),
        }
        changed = true;
    }
    if let Some(Err(error)) = s.stopped.take() {
        s.composer_error = Some(error);
        changed = true;
    }
    // The lists answer for the session they were asked for: another session's are not this one's.
    if let Some((session, Ok(skills))) = s.skills.take()
        && s.current == Some(session)
    {
        s.completion.set_skills(skills);
        changed = true;
    }
    if let Some((session, Ok(files))) = s.project_files.take()
        && s.current == Some(session)
    {
        s.completion.set_files(files);
        changed = true;
    }
    if let Some(answer) = s.models.take() {
        changed |= composer::model_menu::loaded(s, tx, answer);
    }
    if let Some(answer) = s.agent.take() {
        changed |= composer::model_menu::applied(s, tx, answer);
    }
    if let Some(answer) = s.commanded.take() {
        changed |= composer::commands::said(s, tx, answer);
    }
    if let Some(answer) = s.created.take() {
        match answer {
            Ok(id) => open(s, id),
            Err(_) => composer::notice::say(
                s,
                tx,
                composer::notice::Tone::Error,
                "Could not start a new session",
            ),
        }
        changed = true;
    }
    changed
}

fn main() {
    // Process-wide, so before the first window shapes any text.
    for font in theme::MONO_FONTS {
        rune::text::add_static_font(font);
    }
    let mut spec = AppSpec::new("pi-durable-agent", (1100.0, 720.0), State::new, shell::view);
    spec.families = (theme::SANS, theme::MONO);
    spec.scenes = &[
        ("sample", scenes::sample),
        ("tools", scenes::tools),
        ("split", scenes::split),
        ("quote", scenes::quote),
        ("modes", scenes::modes),
        ("queue", scenes::queue),
        ("attach", scenes::attach),
        ("drop", scenes::drop),
        ("notice", scenes::notice),
        ("slash", scenes::slash),
        ("mention", scenes::mention),
        ("picker", scenes::picker),
        ("picker-all", scenes::picker_all),
        ("older", scenes::sample_older),
        ("loading", scenes::sample_loading),
        ("drawer", scenes::sample_drawer),
        ("latte", scenes::sample_latte),
    ];
    spec.setup = Some(|s: &mut State, waker| {
        s.sent.set_waker(waker.clone());
        s.stopped.set_waker(waker.clone());
        s.skills.set_waker(waker.clone());
        s.project_files.set_waker(waker.clone());
        s.models.set_waker(waker.clone());
        s.agent.set_waker(waker.clone());
        s.commanded.set_waker(waker.clone());
        s.created.set_waker(waker.clone());
        s.older.set_waker(waker.clone());
        s.images.set_waker(waker.clone());
        s.waker = Some(waker);
    });
    spec.poll = Some(poll);
    let app = App::new(spec);
    let handle = app.handle();
    app.on_ready(move |_| {
        handle.update(|s, tx| {
            // The window's own chrome (title bar, scroll bars) follows the flavour, not the system.
            tx.set_color_scheme(if s.theme.flavour.dark() {
                ColorScheme::Dark
            } else {
                ColorScheme::Light
            });
            follow_list(s);
        })
    })
    // Quitting must not lose the last write the writers have queued: this waits for them, once.
    .on_close(|s: &mut State, _| {
        s.prefs.flush();
        s.history.flush();
    })
    .run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[test]
    fn on_a_phone_the_drawer_opens_and_a_tapped_session_opens_and_closes_it() {
        let mut state = State::with(Prefs::memory());
        scenes::sample(&mut state);
        let mut rt = Runtime::new(
            state,
            shell::view,
            (390.0, 844.0),
            Env {
                system_dark: true,
                scale: 3.0,
            },
        );
        rt.frame(0.0);

        rt.click("open-drawer");
        rt.frame(1.0 / 60.0);
        assert!(rt.state.drawer);

        rt.click("2");
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.current, Some(2));
        assert!(!rt.state.drawer);
    }

    #[test]
    fn a_wide_window_keeps_the_list_beside_the_conversation() {
        let mut state = State::with(Prefs::memory());
        scenes::sample(&mut state);
        let mut rt = Runtime::new(
            state,
            shell::view,
            (1100.0, 720.0),
            Env {
                system_dark: true,
                scale: 2.0,
            },
        );
        rt.frame(0.0);

        assert!(rt.find("open-drawer").is_none());
        rt.click("3");
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.current, Some(3));
    }

    #[test]
    fn the_last_session_reopens_once_the_first_list_shows_it_and_a_gone_one_is_dropped() {
        let list = r#"{"type":"sessions","sessions":[{"id":2,"title":"a","busy":false,"archived":false,"activeAt":1,"unseen":false}]}"#;
        for (last, opened) in [(2, Some(2)), (9, None)] {
            let mut s = State::with(Prefs::memory());
            s.restore = Some(last);
            let event = serde_json::from_str(list).unwrap();
            s.outbox.send(Frame::List(Ok(event))).unwrap();
            answers(&mut s, &mut Tx::default());
            assert_eq!(s.current, opened);
            assert_eq!(s.restore, None);
        }
    }

    #[test]
    fn a_send_the_server_refuses_keeps_the_draft_and_says_why() {
        let mut s = State::with(Prefs::memory());
        scenes::sample(&mut s);
        // Nothing listens on the discard port: the send fails at once, and no real server is reached.
        s.servers = Servers::new("http://127.0.0.1:9", None);
        s.draft = TextEdit::new("keep me");
        composer::send(&mut s);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while s.composer_error.is_none() && std::time::Instant::now() < deadline {
            answers(&mut s, &mut Tx::default());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(s.composer_error.is_some());
        assert_eq!(s.draft.text, "keep me");
    }

    /// A server that answers every request with `{}`, telling the body of each to the channel.
    fn taking_bodies() -> (String, std::sync::mpsc::Receiver<String>) {
        use std::io::{BufRead, BufReader, Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (told, bodies) = channel();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut length = 0;
                let mut line = String::new();
                while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                    if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap_or(0);
                    }
                    line.clear();
                }
                let mut body = vec![0; length];
                let _ = reader.read_exact(&mut body);
                let _ = told.send(String::from_utf8_lossy(&body).into_owned());
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{}",
                );
            }
        });
        (url, bodies)
    }

    #[test]
    fn a_message_goes_out_behind_its_quotes_which_are_cleared_once_it_went_and_not_the_ones_added_meanwhile()
     {
        let (url, bodies) = taking_bodies();
        let mut s = State::with(Prefs::memory());
        scenes::sample(&mut s);
        s.servers = Servers::new(&url, None);
        s.quotes.add(1, "first words");
        s.draft = TextEdit::new("  and my question  ");
        composer::send(&mut s);
        s.quotes.add(1, "words added while it was on its way");

        // The first request is the server probe, which has no body.
        let body =
            std::iter::from_fn(|| bodies.recv_timeout(std::time::Duration::from_secs(10)).ok())
                .find(|body| !body.is_empty())
                .expect("the message reached the server");
        let sent: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(sent["text"], "> first words\n\nand my question");
        assert_eq!(sent["session"], 1);

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !s.draft.text.is_empty() && std::time::Instant::now() < deadline {
            answers(&mut s, &mut Tx::default());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(s.draft.text.is_empty());
        assert_eq!(s.quotes.of(1), ["words added while it was on its way"]);
    }

    #[test]
    fn quotes_alone_are_a_message_and_a_refused_send_keeps_them() {
        let mut s = State::with(Prefs::memory());
        scenes::sample(&mut s);
        s.servers = Servers::new("http://127.0.0.1:9", None);
        s.quotes.add(1, "only words");
        composer::send(&mut s);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while s.composer_error.is_none() && std::time::Instant::now() < deadline {
            answers(&mut s, &mut Tx::default());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(
            s.composer_error.is_some(),
            "the send was made, with nothing but a quote"
        );
        assert_eq!(s.quotes.of(1), ["only words"]);
    }

    #[test]
    fn a_second_send_while_the_first_is_on_its_way_does_nothing() {
        let (url, bodies) = taking_bodies();
        let mut s = State::with(Prefs::memory());
        scenes::sample(&mut s);
        s.servers = Servers::new(&url, None);
        s.quotes.add(1, "words");
        s.draft = TextEdit::new("once");
        composer::send(&mut s);
        composer::send(&mut s);

        let sent: Vec<String> = std::iter::from_fn(|| {
            bodies
                .recv_timeout(std::time::Duration::from_millis(1500))
                .ok()
        })
        .filter(|body| !body.is_empty())
        .collect();
        assert_eq!(sent.len(), 1, "{sent:?}");
    }
}
