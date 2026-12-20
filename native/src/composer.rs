//! The composer, as web's sends: Return sends, Shift+Return breaks the line. While the agent works
//! a message steers the run (web's default mode) and Stop ends it. Web's mode menu, attachments,
//! commands and model chip are later steps.

use rune::tok::{self, type_};
use rune::{El, auto_grow, row, text, text_input};

use crate::{State, api};

pub fn view(s: &State) -> El {
    let t = tok::theme(true);
    let field = text_input(&s.draft, type_::BODY)
        .key("draft")
        .label("Message")
        .placeholder("Message", t.text_secondary)
        .color(t.text)
        .w_full()
        .on_edit(|s: &mut State| &mut s.draft)
        .on_submit(|s: &mut State, _| send(s));
    let field = auto_grow(field, 1, 8)
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .padding(10.0)
        .radius(10.0)
        .fill(t.card);
    let stop = s
        .conversation
        .live
        .busy
        .then(|| button("stop", "Stop", t.control_off).on_press(stop));
    let send_button = button("send", "Send", tok::accent(0, true)).on_press(send);
    let error = s.composer_error.as_deref().map(|error| {
        text(error)
            .wrap()
            .font(type_::LABEL)
            .color(t.text_secondary)
            .px(16.0)
    });
    rune::col()
        .key("composer")
        .w_full()
        .gap(6.0)
        .pb(8.0)
        .children(error)
        .child(
            row()
                .w_full()
                .px(12.0)
                .gap(8.0)
                .child(field)
                .children(stop)
                .child(send_button),
        )
}

fn button(key: &'static str, label: &'static str, fill: rune::Color) -> El {
    let t = tok::theme(true);
    text(label)
        .key(key)
        .role("button")
        .label(label)
        .font(type_::LABEL)
        .color(t.text)
        .px(14.0)
        .py(10.0)
        .radius(10.0)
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
    s.sent.request(s.server.clone(), move |server| {
        api::send(&server, session, &said, mode).map(|()| Some(said))
    });
}

fn stop(s: &mut State) {
    let Some(session) = s.current else { return };
    s.sent.request(s.server.clone(), move |server| {
        api::abort(&server, session).map(|()| None)
    });
}
