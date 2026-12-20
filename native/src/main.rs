//! The native client: the server's live session list beside the conversation, as the web shell lays
//! them out.
//! `cargo run` opens it; `cargo run -- --snap target/window.png --scene sample` renders it headless
//! (`--size 390x844` for a phone's width, `--scene drawer` for its open session list).

#![forbid(unsafe_code)]

mod api;
mod composer;
mod conversation;
mod format;
mod paging;
mod prefs;
mod protocol;
mod shell;
mod sse;
mod step_summary;
mod theme;
mod transcript;
mod turns;

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use api::Servers;
use conversation::Conversation;
use prefs::Prefs;
use protocol::{ClientHistory, ServerEvent, SessionSummary, SessionsEvent};
use rune::machine::Attempt;
use rune::{App, AppSpec, ColorScheme, Latest, TextEdit, Tx, WakeKey, Waker};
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
    /// The transcript's height, as its scroll viewport last reported it.
    viewport: f32,
    /// The page of older entries asked for, with the attempt that asked.
    older: Latest<(Attempt, Result<ClientHistory, String>)>,
    /// The folds the reader opened, by key: groups, thoughts, compaction summaries. Keys name the
    /// open session's turns, so they are dropped when another session opens.
    opened: HashSet<String>,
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
            viewport: 0.0,
            older: Latest::default(),
            opened: HashSet::new(),
            now: unix_ms(),
            epoch: unix_ms(),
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
    s.opened.clear();
    s.older.cancel();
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

/// The session list, with the first session open.
fn sample_list(s: &mut State) {
    let rows = r#"[
        {"id":1,"title":"Fix the composer on the phone","busy":true,"archived":false,"activeAt":3,"unseen":false},
        {"id":2,"title":"A session whose title is far too long to fit on one line of the session list, so it is cut","busy":false,"archived":false,"activeAt":2,"unseen":true},
        {"id":3,"title":null,"busy":false,"archived":false,"activeAt":null,"unseen":false}
    ]"#;
    s.rows = serde_json::from_str(rows).unwrap_or_default();
    s.status = Status::Ready;
    s.current = Some(1);
}

fn sample(s: &mut State) {
    sample_list(s);
    // What a long session holds: groups with thinking, calls and a failed one, statistics, a
    // compaction, an answer that ended in an error, and one that is streaming now.
    // Fixed, so a capture is the same on every run (the clock stays at 0 headless): 2025-06-15 15:20:00 UTC.
    s.epoch = 1_750_000_800_000.0;
    let at = |ago: f64| s.epoch - ago * 1000.0;
    let hello = format!(
        r###"{{"type":"hello","session":1,"more":false,"model":"m","live":{{"busy":true,"startedAt":{live_start},
        "usage":{{"input":0,"output":0,"cost":0}},
        "tools":[{{"callId":"d","name":"bash","status":"running"}}],
        "blocks":[{{"type":"text","text":"The composer now keeps its height when the keyboard"}}]}},"entries":[
        {{"id":1,"kind":"compaction","summary":"## Goal\nThe composer jumps on the phone.\n\n- the shell is `web/src/app.tsx`"}},
        {{"id":2,"kind":"user","text":"The composer jumps when the keyboard opens on the phone. Fix it.","at":{t0}}},
        {{"id":3,"kind":"assistant","blocks":[{{"type":"thinking","text":"The visual viewport shrinks when the keyboard opens, so anything sized from the window jumps."}},{{"type":"toolCall","id":"a","name":"read","args":{{"path":"web/src/composer/composer.tsx"}}}},{{"type":"toolCall","id":"b","name":"grep","args":{{"pattern":"visualViewport"}}}}],
          "stats":{{"model":"claude-sonnet-4-5","thinkingLevel":"high","stopReason":"toolUse","input":18400,"cached":12000,"output":640,"cost":0.043,"startedAt":{t1},"durationMs":4200}}}},
        {{"id":4,"kind":"toolResult","callId":"a","name":"read","text":"one\ntwo\nthree","isError":false,"at":{t2},"durationMs":12}},
        {{"id":5,"kind":"toolResult","callId":"b","name":"grep","text":"No matches found","isError":false,"at":{t2}}},
        {{"id":6,"kind":"assistant","blocks":[{{"type":"text","text":"Looking at **the composer** first:\n\n```ts\nconst height = visualViewport.height;\n```"}},{{"type":"toolCall","id":"c","name":"edit","args":{{"path":"web/src/composer/composer.tsx","edits":[{{"oldText":"a\nb","newText":"a\nc\nd"}}]}}}},{{"type":"toolCall","id":"e","name":"read","args":{{"path":"/home/me/.pi/agent/skills/tdd/SKILL.md"}}}},{{"type":"toolCall","id":"f","name":"bash","args":{{"command":"pnpm test"}}}}],
          "stats":{{"model":"claude-sonnet-4-5","thinkingLevel":"high","stopReason":"toolUse","input":21000,"cached":0,"output":900,"cost":0.061,"startedAt":{t3},"durationMs":6100}}}},
        {{"id":7,"kind":"toolResult","callId":"c","name":"edit","text":"ok","isError":false,"at":{t3},"durationMs":30}},
        {{"id":8,"kind":"toolResult","callId":"e","name":"read","text":"skill","isError":false,"at":{t3}}},
        {{"id":9,"kind":"toolResult","callId":"f","name":"bash","text":"ℹ pass 46\nℹ fail 2\nℹ duration_ms 3112.5","isError":true,"at":{t3},"durationMs":3200}},
        {{"id":10,"kind":"user","text":"Now the sidebar does the same.","at":{t4}}},
        {{"id":11,"kind":"assistant","blocks":[{{"type":"thinking","text":"..."}}],"error":"529 {{\"type\":\"error\",\"error\":{{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}},\"request_id\":\"req_011\"}}",
          "stats":{{"model":"claude-sonnet-4-5","stopReason":"error","input":22000,"cached":0,"output":0,"cost":0,"startedAt":{t4},"durationMs":900}}}},
        {{"id":12,"kind":"user","text":"Try again.","at":{t5}}},
        {{"id":13,"kind":"assistant","blocks":[{{"type":"thinking","text":"Run the checks before answering."}},{{"type":"toolCall","id":"d","name":"bash","args":{{"command":"pnpm check"}}}}],
          "stats":{{"model":"claude-sonnet-4-5","thinkingLevel":"high","stopReason":"toolUse","input":22400,"cached":19000,"output":120,"cost":0.012,"startedAt":{t6},"durationMs":2000}}}}
    ]}}"###,
        t0 = at(600.0),
        t1 = at(595.0),
        t2 = at(590.0),
        t3 = at(560.0),
        t4 = at(300.0),
        t5 = at(20.0),
        t6 = at(14.0),
        live_start = at(8.0),
    );
    if let Ok(event) = serde_json::from_str(&hello) {
        s.conversation.apply(event);
    }
    s.now = s.epoch;
}

/// A session with older entries still to ask for: the room above its first turn.
fn sample_older(s: &mut State) {
    sample_list(s);
    let hello = r#"{"type":"hello","session":1,"more":true,"model":"m","live":{"busy":false},"entries":[
        {"id":8,"kind":"user","text":"What did we decide about the composer?"},
        {"id":9,"kind":"assistant","blocks":[{"type":"text","text":"To keep its height when the keyboard opens."}]}]}"#;
    if let Ok(event) = serde_json::from_str(hello) {
        s.conversation.apply(event);
    }
}

/// A session whose stream has not answered yet.
fn sample_loading(s: &mut State) {
    sample_list(s);
}

fn sample_drawer(s: &mut State) {
    sample(s);
    s.drawer = true;
}

fn sample_latte(s: &mut State) {
    sample(s);
    s.theme = Theme::new(Flavour::Latte);
}

/// Wakes `poll` once a second while a run goes on, so the clocks the transcript shows tick.
const CLOCK: WakeKey = WakeKey::new(1);

fn unix_ms() -> f64 {
    rune::time::system_now()
        .duration_since(rune::time::UNIX_EPOCH)
        .map_or(0.0, |since| since.as_secs_f64() * 1000.0)
}

fn poll(s: &mut State, _: f64, tx: &mut Tx) -> bool {
    let mut changed = answers(s, tx);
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
    if let Some((attempt, page)) = s.older.take() {
        changed |= land(s, tx, attempt, page);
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
        ("older", sample_older),
        ("loading", sample_loading),
        ("drawer", sample_drawer),
        ("latte", sample_latte),
    ];
    spec.setup = Some(|s: &mut State, waker| {
        s.sent.set_waker(waker.clone());
        s.older.set_waker(waker.clone());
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
            answers(&mut s, &mut Tx::default());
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
            answers(&mut s, &mut Tx::default());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(s.composer_error.is_some());
        assert_eq!(s.draft.text, "keep me");
    }
}
