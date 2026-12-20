//! The person's own message: a panel with the accent stripe down its left edge, and the time it was sent.

use rune::time::LocalTime;
use rune::{El, el, row, text};

use crate::theme::{STRIPE, Theme, text as type_};
use crate::turns::User;

pub fn view(t: &Theme, user: User) -> El {
    // Web's `Intl.DateTimeFormat` with `hourCycle: "h23"`, in the OS's time zone.
    let sent = user.at.map(|at| {
        let local = LocalTime::at(at as i64);
        text(format!("{:02}:{:02}", local.hour, local.minute))
            .font(type_::META)
            .color(t.faint)
            .self_end()
    });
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
                    text(user.text)
                        .font(type_::INTERFACE)
                        .color(t.ink)
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .wrap(),
                )
                .children(sent),
        )
}
