//! The native client: the server's session list, fetched once when the window opens.
//! `cargo run` opens it; `cargo run -- --snap target/window.png --scene sample` renders it headless.

#![forbid(unsafe_code)]

mod api;
mod protocol;

use protocol::SessionSummary;
use rune::tok::{self, type_};
use rune::{App, AppSpec, Cx, El, GrowthSpec, Latest, ScrollSpec, Tx, col, row, text};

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
}

impl State {
    fn new() -> Self {
        Self {
            server: api::server(),
            rows: Vec::new(),
            status: Status::Loading,
            latest: Latest::default(),
        }
    }
}

fn load(s: &mut State) {
    s.status = Status::Loading;
    s.latest.request(s.server.clone(), |server| {
        api::sessions(&server).map(protocol::shown)
    });
}

fn session_row(s: &State, i: usize) -> El {
    let t = tok::theme(true);
    let session = &s.rows[i];
    let meta = if session.busy {
        Some("working")
    } else if session.unseen {
        Some("new answer")
    } else {
        None
    };
    col()
        .w_full()
        .px(16.0)
        .py(10.0)
        .gap(2.0)
        .child(
            text(session.title.as_deref().unwrap_or("New session"))
                .font(type_::BODY)
                .color(t.text)
                .max_lines(1),
        )
        .children(meta.map(|meta| text(meta).font(type_::LABEL).color(t.text_secondary)))
}

fn view(s: &State, cx: &mut Cx<State>) -> El {
    let t = tok::theme(true);
    let [top, right, bottom, left] = cx.safe_area();
    // On macOS the content runs under the titlebar: the header is the titlebar, clear of the traffic lights.
    let header = row()
        .w_full()
        .h(28.0)
        .pl(16.0_f32.max(cx.titlebar_inset() + 8.0))
        .center_y()
        .window_drag()
        .child(text("Sessions").font(type_::TITLE).color(t.text));
    let body = match &s.status {
        Status::Loading => text("Loading sessions…")
            .font(type_::BODY)
            .color(t.text_secondary)
            .px(16.0),
        Status::Failed(error) => text(format!("{}: {error}. Tap to try again.", s.server))
            .font(type_::BODY)
            .color(t.text_secondary)
            .px(16.0)
            .key("retry")
            .on_press(load),
        Status::Ready => col()
            .key("sessions")
            .w_full()
            .grow(1.0)
            .shrink()
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(
                col()
                    .key("rows")
                    .w_full()
                    .growth(GrowthSpec::default())
                    .virtual_rows(
                        s.rows.len(),
                        52.0,
                        |s: &State, i| s.rows[i].id.to_string().into(),
                        session_row,
                    ),
            ),
    };
    col()
        .w_full()
        .h_full()
        .pt(top)
        .pr(right)
        .pb(bottom)
        .pl(left)
        .gap(8.0)
        .fill(t.bg)
        .child(header)
        .child(body)
}

fn sample(s: &mut State) {
    let rows = r#"[
        {"id":1,"title":"Fix the composer on the phone","busy":true,"archived":false,"activeAt":3,"unseen":false},
        {"id":2,"title":"A session whose title is far too long to fit on one line of the session list, so it is cut","busy":false,"archived":false,"activeAt":2,"unseen":true},
        {"id":3,"title":null,"busy":false,"archived":false,"activeAt":null,"unseen":false}
    ]"#;
    s.rows = serde_json::from_str(rows).unwrap_or_default();
    s.status = Status::Ready;
}

fn main() {
    let mut spec = AppSpec::new("pi-durable-agent", (480.0, 640.0), State::new, view);
    spec.scenes = &[("sample", sample)];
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
