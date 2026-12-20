//! The native client: the server's session list beside the conversation, as the web shell lays them out.
//! `cargo run` opens it; `cargo run -- --snap target/window.png --scene sample` renders it headless
//! (`--size 390x844` for a phone's width, `--scene drawer` for its open session list).

#![forbid(unsafe_code)]

mod api;
mod protocol;
mod shell;

use protocol::SessionSummary;
use rune::{App, AppSpec, Latest, Tx};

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
}

impl State {
    fn new() -> Self {
        Self {
            server: api::server(),
            rows: Vec::new(),
            status: Status::Loading,
            latest: Latest::default(),
            current: None,
            drawer: false,
        }
    }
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
}

fn sample_drawer(s: &mut State) {
    sample(s);
    s.drawer = true;
}

fn main() {
    let mut spec = AppSpec::new("pi-durable-agent", (1100.0, 720.0), State::new, shell::view);
    spec.scenes = &[("sample", sample), ("drawer", sample_drawer)];
    spec.setup = Some(|s: &mut State, waker| s.latest.set_waker(waker));
    spec.poll = Some(|s: &mut State, _, _: &mut Tx| {
        let Some(answer) = s.latest.take() else {
            return false;
        };
        match answer {
            Ok(rows) => (s.rows, s.status) = (rows, Status::Ready),
            Err(error) => s.status = Status::Failed(error),
        }
        true
    });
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
}
