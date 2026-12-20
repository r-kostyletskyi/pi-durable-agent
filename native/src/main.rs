//! The native client: the server's session list beside the conversation, as the web shell lays them out.
//! `cargo run` opens it; `cargo run -- --snap target/window.png --scene sample` renders it headless
//! (`--size 390x844` for a phone's width, `--scene drawer` for its open session list).

#![forbid(unsafe_code)]

mod api;
mod composer;
mod conversation;
mod protocol;
mod shell;
mod sse;
mod transcript;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

use conversation::Conversation;
use protocol::{ServerEvent, SessionSummary};
use rune::{App, AppSpec, Latest, TextEdit, Tx, Waker};

enum Status {
    Loading,
    Ready,
    Failed(String),
}

struct State {
    server: String,
    rows: Vec<SessionSummary>,
    status: Status,
    latest: Latest<Result<Vec<SessionSummary>, String>>,
    /// The open session, by id: rows come and go under it.
    current: Option<u64>,
    /// Whether the session list is open over the conversation, on a narrow window.
    drawer: bool,
    /// The open session's transcript, fed by its event stream.
    conversation: Conversation,
    /// Set to stop the open session's stream.
    stream: Option<Arc<AtomicBool>>,
    /// Frames from the streams, by session: a frame from a stream already stopped is dropped.
    inbox: Receiver<(u64, ServerEvent)>,
    outbox: Sender<(u64, ServerEvent)>,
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
        let (outbox, inbox) = channel();
        Self {
            server: api::server(),
            rows: Vec::new(),
            status: Status::Loading,
            latest: Latest::default(),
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
    s.conversation = Conversation::default();
    if let Some(stop) = s.stream.take() {
        stop.store(true, Ordering::Relaxed);
    }
    let Some(waker) = s.waker.clone() else { return };
    let stop = Arc::new(AtomicBool::new(false));
    s.stream = Some(stop.clone());
    let outbox = s.outbox.clone();
    api::follow(s.server.clone(), id, stop, move |event| {
        if outbox.send((id, event)).is_ok() {
            waker();
        }
    });
}

fn load(s: &mut State) {
    s.status = Status::Loading;
    s.latest.request(s.server.clone(), |server| {
        api::sessions(&server).map(protocol::shown)
    });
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

fn poll(s: &mut State, _: f64, _: &mut Tx) -> bool {
    answers(s)
}

/// Takes what the background work answered: stream frames, the list, and sends.
fn answers(s: &mut State) -> bool {
    let mut changed = false;
    while let Ok((session, event)) = s.inbox.try_recv() {
        if s.current == Some(session) {
            s.conversation.apply(event);
            changed = true;
        }
    }
    if let Some(answer) = s.sent.take() {
        match answer {
            Ok(Some(said)) if s.draft.text.trim() == said => s.draft.clear(),
            Ok(_) => {}
            Err(error) => s.composer_error = Some(error),
        }
        changed = true;
    }
    let Some(answer) = s.latest.take() else {
        return changed;
    };
    match answer {
        Ok(rows) => (s.rows, s.status) = (rows, Status::Ready),
        Err(error) => s.status = Status::Failed(error),
    }
    true
}

fn main() {
    let mut spec = AppSpec::new("pi-durable-agent", (1100.0, 720.0), State::new, shell::view);
    spec.scenes = &[("sample", sample), ("drawer", sample_drawer)];
    spec.setup = Some(|s: &mut State, waker| {
        s.latest.set_waker(waker.clone());
        s.sent.set_waker(waker.clone());
        s.waker = Some(waker);
    });
    spec.poll = Some(poll);
    let app = App::new(spec);
    let handle = app.handle();
    app.on_ready(move |_| handle.update(|s, _| load(s))).run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[test]
    fn on_a_phone_the_drawer_opens_and_a_tapped_session_opens_and_closes_it() {
        let mut state = State::new();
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
        let mut state = State::new();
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
    fn a_send_the_server_refuses_keeps_the_draft_and_says_why() {
        let mut s = State::new();
        sample(&mut s);
        // Nothing listens on the discard port: the send fails at once, and no real server is reached.
        s.server = "http://127.0.0.1:9".to_owned();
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
