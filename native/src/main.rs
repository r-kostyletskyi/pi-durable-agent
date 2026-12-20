//! The native client: the server's live session list beside the conversation, as the web shell lays
//! them out.
//! `cargo run` opens it; `cargo run -- --snap target/window.png --scene sample` renders it headless
//! (`--size 390x844` for a phone's width, `--scene drawer` for its open session list).

#![forbid(unsafe_code)]

mod api;
mod composer;
mod conversation;
mod prefs;
mod protocol;
mod shell;
mod sse;
mod theme;
mod transcript;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

use api::Servers;
use conversation::Conversation;
use prefs::Prefs;
use protocol::{ServerEvent, SessionSummary, SessionsEvent};
use rune::{App, AppSpec, ColorScheme, Latest, TextEdit, Tx, Waker};
use theme::{Flavour, Theme};

/// What the stream threads hand the UI thread, each frame tagged by the stream it came from.
enum Frame {
    List(Result<SessionsEvent, String>),
    Session(u64, ServerEvent),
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
    /// Set to stop the open session's stream.
    stream: Option<Arc<AtomicBool>>,
    /// Frames from the streams: a session's frame from a stream already stopped is dropped.
    inbox: Receiver<Frame>,
    outbox: Sender<Frame>,
    /// Wakes `poll` from another thread; absent in a headless test, which then opens no stream.
    waker: Option<Waker>,
    /// What is being typed to the open session.
    draft: TextEdit,
    /// The answer to the last send or stop: the text it sent, or none for a stop.
    sent: Latest<Result<Option<String>, String>>,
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
        Self {
            theme: Theme::new(prefs.flavour()),
            servers: Servers::from_prefs(&prefs),
            restore: prefs.last_session(),
            prefs,
            rows: Vec::new(),
            status: Status::Loading,
            current: None,
            drawer: false,
            conversation: Conversation::default(),
            stream: None,
            inbox,
            outbox,
            waker: None,
            draft: TextEdit::default(),
            sent: Latest::default(),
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
    s.current = Some(id);
    s.prefs.set_last_session(id);
    s.conversation = Conversation::default();
    if let Some(stop) = s.stream.take() {
        stop.store(true, Ordering::Relaxed);
    }
    let Some(waker) = s.waker.clone() else { return };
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

fn sample(s: &mut State) {
    let rows = r#"[
        {"id":1,"title":"Fix the composer on the phone","busy":true,"archived":false,"activeAt":3,"unseen":false},
        {"id":2,"title":"A session whose title is far too long to fit on one line of the session list, so it is cut","busy":false,"archived":false,"activeAt":2,"unseen":true},
        {"id":3,"title":null,"busy":false,"archived":false,"activeAt":null,"unseen":false}
    ]"#;
    s.rows = serde_json::from_str(rows).unwrap_or_default();
    s.status = Status::Ready;
    s.current = Some(1);
    let hello = r#"{"type":"hello","session":1,"more":false,"model":"m","live":{"busy":true,"usage":{"input":0,"output":0,"cost":0},
        "blocks":[{"type":"text","text":"The composer now keeps its height when the keyboard"}]},"entries":[
        {"id":1,"kind":"user","text":"The composer jumps when the keyboard opens on the phone. Fix it."},
        {"id":2,"kind":"assistant","blocks":[{"type":"thinking","text":"..."},{"type":"text","text":"Looking at **the composer** first:\n\n```ts\nconst height = visualViewport.height;\n```"},{"type":"toolCall","id":"a","name":"read","args":{"path":"web/src/composer/composer.tsx"}}]},
        {"id":3,"kind":"toolResult","callId":"a","name":"read","text":"...","isError":false},
        {"id":4,"kind":"assistant","blocks":[{"type":"toolCall","id":"b","name":"bash","args":{"command":"pnpm test"}}]},
        {"id":5,"kind":"toolResult","callId":"b","name":"bash","text":"1 test failed","isError":true}
    ]}"#;
    if let Ok(event) = serde_json::from_str(hello) {
        s.conversation.apply(event);
    }
}

fn sample_drawer(s: &mut State) {
    sample(s);
    s.drawer = true;
}

fn sample_latte(s: &mut State) {
    sample(s);
    s.theme = Theme::new(Flavour::Latte);
}

fn poll(s: &mut State, _: f64, _: &mut Tx) -> bool {
    answers(s)
}

/// Takes what the background work answered: stream frames and sends.
fn answers(s: &mut State) -> bool {
    let mut changed = false;
    while let Ok(frame) = s.inbox.try_recv() {
        match frame {
            Frame::Session(session, event) if s.current == Some(session) => {
                s.conversation.apply(event)
            }
            Frame::Session(..) => continue,
            Frame::List(Ok(event)) => {
                s.rows = protocol::with_sessions_event(std::mem::take(&mut s.rows), event);
                s.status = Status::Ready;
                if let Some(id) = s.restore.take()
                    && s.current.is_none()
                    && s.rows.iter().any(|row| row.id == id)
                {
                    open(s, id);
                }
            }
            // Rows already shown stay while the stream reconnects; only an empty list says why.
            Frame::List(Err(error)) if s.rows.is_empty() => s.status = Status::Failed(error),
            Frame::List(Err(_)) => continue,
        }
        changed = true;
    }
    if let Some(answer) = s.sent.take() {
        match answer {
            Ok(Some(said)) if s.draft.text.trim() == said => s.draft.clear(),
            Ok(_) => {}
            Err(error) => s.composer_error = Some(error),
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
        ("sample", sample),
        ("drawer", sample_drawer),
        ("latte", sample_latte),
    ];
    spec.setup = Some(|s: &mut State, waker| {
        s.sent.set_waker(waker.clone());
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
    .run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[test]
    fn on_a_phone_the_drawer_opens_and_a_tapped_session_opens_and_closes_it() {
        let mut state = State::with(Prefs::memory());
        sample(&mut state);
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
        sample(&mut state);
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
            answers(&mut s);
            assert_eq!(s.current, opened);
            assert_eq!(s.restore, None);
        }
    }

    #[test]
    fn a_send_the_server_refuses_keeps_the_draft_and_says_why() {
        let mut s = State::with(Prefs::memory());
        sample(&mut s);
        // Nothing listens on the discard port: the send fails at once, and no real server is reached.
        s.servers = Servers::new("http://127.0.0.1:9", None);
        s.draft = TextEdit::new("keep me");
        composer::send(&mut s);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while s.composer_error.is_none() && std::time::Instant::now() < deadline {
            answers(&mut s);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(s.composer_error.is_some());
        assert_eq!(s.draft.text, "keep me");
    }
}
