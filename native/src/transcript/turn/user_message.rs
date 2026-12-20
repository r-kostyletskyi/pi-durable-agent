//! The person's own message: a panel with the accent stripe down its left edge, the time it was sent,
//! and in it the files it was sent with, the words quoted from an answer, then what they wrote.

use rune::time::LocalTime;
use rune::{El, col, el, row, text};

use super::message_body;
use crate::State;
use crate::quote::split_quote;
use crate::theme::{STRIPE, text as type_};
use crate::turns::User;
use crate::ui::{attachments, quote};

pub fn view(s: &State, key: &str, user: User) -> El {
    let t = &s.theme;
    // Web's `Intl.DateTimeFormat` with `hourCycle: "h23"`, in the OS's time zone.
    let sent = user.at.map(|at| {
        let local = LocalTime::at(at as i64);
        text(format!("{:02}:{:02}", local.hour, local.minute))
            .font(type_::META)
            .color(t.faint)
            .self_end()
    });
    let (quotes, rest) = match split_quote(user.text) {
        Some((quotes, rest)) => (quotes, rest),
        None => (Vec::new(), user.text.to_owned()),
    };
    let words = message_body::view(t, &rest);
    row()
        .w_full()
        .fill(t.panel)
        .child(el().w(STRIPE).fill(t.accent))
        .child(
            row()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(12.0)
                .pl(13.0)
                .pr(12.0)
                .py(8.0)
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .gap(6.0)
                        .children(
                            (!user.files.is_empty())
                                .then(|| attachments::files(s, &format!("{key}/file"), user.files)),
                        )
                        .children(quotes.iter().enumerate().map(|(at, words)| {
                            quote::view(t, &format!("{key}/quote-{at}"), words, None)
                        }))
                        .children(words),
                )
                .children(sent),
        )
}
