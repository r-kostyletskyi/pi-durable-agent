//! The native client's first window: proves Rune builds and opens here, nothing more yet.
//! `cargo run` opens it; `cargo run -- --snap target/window.png` renders it headless.

#![forbid(unsafe_code)]

use rune::tok::{self, type_};
use rune::{AppSpec, Cx, El, col, text};

#[derive(Default)]
struct State;

fn view(_: &State, _: &mut Cx<State>) -> El {
    let t = tok::theme(true);
    col()
        .w_full()
        .h_full()
        .center()
        .fill(t.bg)
        .child(text("pi-durable-agent").font(type_::TITLE).color(t.text))
}

fn main() {
    rune::run(AppSpec::new(
        "pi-durable-agent",
        (480.0, 320.0),
        State::default,
        view,
    ));
}
