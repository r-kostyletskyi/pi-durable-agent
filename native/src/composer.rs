//! The composer, as web's sends: Return sends, Shift+Return breaks the line. While the agent works
//! a message steers the run (web's default mode) and Stop ends it. Web's mode menu, attachments,
//! commands and model chip are later steps.

use rune::tok::TextStyle;
use rune::{Color, El, auto_grow, col, el, row, text, text_input};

use crate::theme::{text as type_, text::medium};
use crate::{State, api};

pub fn view(s: &State) -> El {
    let t = &s.theme;
    let field = text_input(&s.draft, type_::INTERFACE)
        .key("draft")
        .label("Message")
        .placeholder("Ask the agent to change something…", t.faint)
        .color(t.ink)
        .w_full()
        .on_edit(|s: &mut State| &mut s.draft)
        .on_submit(|s: &mut State, _| send(s));
    let field = auto_grow(field, 1, 8).w_full();
    let stop = s.conversation.live.busy.then(|| {
        button(
            "stop",
            "Stop",
            t.danger.alpha(0.2),
            t.danger,
            type_::INTERFACE,
        )
        .hover_fill(t.danger.alpha(0.3))
        .on_press(stop)
    });
    let send_button = button(
        "send",
        "Send",
        t.accent,
        t.on_accent,
        medium(type_::INTERFACE),
    )
    .hover_fill(t.accent.alpha(0.9))
    .on_press(send);
    let error = s
        .composer_error
        .as_deref()
        .map(|error| text(error).wrap().font(type_::META).color(t.danger));
    // Web's field box: a rule around the field and, under it, the buttons on the right.
    let compose = col()
        .w_full()
        .padding(8.0)
        .gap(6.0)
        .fill(t.sunken)
        .border(1.0, t.edge)
        .focus_within_ring(1.0, -1.0, t.accent)
        .child(field)
        .child(
            row()
                .w_full()
                .gap(6.0)
                .child(el().grow(1.0))
                .children(stop)
                .child(send_button),
        );
    col()
        .key("composer")
        .w_full()
        .px(16.0)
        .pt(8.0)
        .pb(8.0)
        .gap(6.0)
        .children(error)
        .child(compose)
}

fn button(key: &'static str, label: &'static str, fill: Color, ink: Color, font: TextStyle) -> El {
    text(label)
        .key(key)
        .role("button")
        .label(label)
        .font(font)
        .color(ink)
        .px(12.0)
        .py(6.0)
        .fill(fill)
}

/// Sends the draft to the open session; the draft clears once the server took it, unless it was
/// edited meanwhile.
pub fn send(s: &mut State) {
    let said = s.draft.text.trim().to_owned();
    let Some(session) = s.current.filter(|_| !said.is_empty()) else {
        return;
    };
    // Web's default while a run goes on: the message reaches the agent after its next tool round.
    let mode = s.conversation.live.busy.then_some("steer");
    s.composer_error = None;
    s.sent.request(s.servers.clone(), move |servers| {
        api::send(&servers.current(), session, &said, mode).map(|()| Some(said))
    });
}

fn stop(s: &mut State) {
    let Some(session) = s.current else { return };
    s.sent.request(s.servers.clone(), move |servers| {
        api::abort(&servers.current(), session).map(|()| None)
    });
}
