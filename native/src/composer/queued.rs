//! Messages waiting in `pi.inbox`, above the composer's box: one card each with the mode, the text, and
//! the two things one may do to it (web's `queued.tsx`).

use rune::{El, Icon, col, el, icon, row, text};

use super::queued_actions;
use crate::State;
use crate::protocol::{ClientQueued, QueuedMode};
use crate::quote::split_quote;
use crate::theme::{STRIPE, Theme, text as type_, text::medium};
use crate::ui::icons::{BOT, CLOCK, PAPERCLIP, PENCIL, X, ZAP};
use crate::ui::quote as quote_card;

/// Web's `sm` breakpoint: from this width a card also says when its message is read.
const SM: f32 = 640.0;

/// What a mode means, told on the card itself: the icon, the colour of the stripe and the words.
struct Look {
    icon: &'static Icon,
    label: &'static str,
    hint: &'static str,
}

const fn mode_look(mode: QueuedMode) -> Look {
    match mode {
        QueuedMode::Steer => Look {
            icon: &ZAP,
            label: "Steer",
            hint: "after this step",
        },
        QueuedMode::FollowUp => Look {
            icon: &CLOCK,
            label: "Queued",
            hint: "after the answer",
        },
    }
}

pub fn view(s: &State, session: u64, window_width: f32) -> Option<El> {
    let items = s.conversation.live.queued();
    (!items.is_empty()).then(|| {
        col().key("queued").w_full().gap(6.0).children(
            items
                .iter()
                .map(|item| card(s, session, item, window_width >= SM)),
        )
    })
}

fn card(s: &State, session: u64, item: &ClientQueued, wide: bool) -> El {
    let t: &Theme = &s.theme;
    let mode = mode_look(item.mode);
    // A message an agent wrote waits as the agent's, not the person's: its name instead of the mode.
    let (mark, tone, label) = match &item.author {
        None => (
            mode.icon,
            match item.mode {
                QueuedMode::Steer => t.accent,
                QueuedMode::FollowUp => t.info,
            },
            mode.label.to_owned(),
        ),
        Some(author) => (
            &BOT,
            t.agent,
            format!("{} · {}", author.name, mode.label.to_lowercase()),
        ),
    };
    let key = format!("queued-{}", item.id);
    // A message may start with words quoted from an answer: they read as a quote here too.
    let written = split_quote(&item.text);
    let body = written
        .as_ref()
        .map_or(item.text.as_str(), |(_, rest)| rest.as_str());
    let open = s.queue_open == Some(item.id);
    let id = item.id;

    let meta = row()
        .gap(4.0)
        .center_y()
        .child(icon(mark, 12.0).color(tone))
        .child(text(label).font(medium(type_::META)).color(tone))
        .children(wide.then(|| {
            text(format!("· {}", mode.hint))
                .font(type_::META)
                .color(t.faint)
        }));
    // The queue is a draft waiting for a boundary: reading it is the one thing a tap does.
    let words = (!body.is_empty()).then(|| {
        let words = text(body.to_owned())
            .font(type_::INTERFACE)
            .color(t.ink)
            .wrap_anywhere()
            .w_full();
        el().key(format!("{key}/text"))
            .role("button")
            .label("Read the whole message")
            .mt(2.0)
            .w_full()
            .press_on_return()
            .on_press(move |s: &mut State| {
                s.queue_open = if s.queue_open == Some(id) {
                    None
                } else {
                    Some(id)
                };
            })
            .child(if open { words } else { words.max_lines(2) })
    });
    let files = (!item.files.is_empty()).then(|| {
        row()
            .mt(4.0)
            .gap(4.0)
            .center_y()
            .child(icon(&PAPERCLIP, 12.0).color(t.faint))
            .child(
                text(
                    item.files
                        .iter()
                        .map(|file| file.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", "),
                )
                .font(type_::META)
                .color(t.faint)
                .truncate()
                .shrink()
                .min_w(0.0),
            )
    });
    let content = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .child(meta)
        .children(written.iter().flat_map(|(quotes, _)| {
            quotes.iter().map(|words| {
                quote_card::view(
                    t,
                    &format!("{key}/quote-{}", quote_card::id_of(words)),
                    words,
                    None,
                )
            })
        }))
        .children(words)
        .children(files);

    let edit = item.author.is_none().then(|| {
        let item = item.clone();
        action(
            t,
            &key,
            "edit",
            "Edit and send again",
            &PENCIL,
            14.0,
            move |s, _| {
                queued_actions::withdraw(s, session, item.clone(), true);
            },
        )
    });
    let item = item.clone();
    let remove = action(
        t,
        &key,
        "remove",
        "Remove from the queue",
        &X,
        16.0,
        move |s, _| {
            queued_actions::withdraw(s, session, item.clone(), false);
        },
    );

    row()
        .key(key)
        .w_full()
        .gap(6.0)
        .pl(12.0)
        .pr(4.0)
        .py(6.0)
        .fill(t.raised)
        .border(1.0, t.edge)
        .clip_rounded(0.0)
        .child(el().absolute(0.0, 0.0).w(STRIPE).h_full().fill(tone))
        .child(content)
        .child(row().children(edit).child(remove))
}

/// An icon button at a card's end: web's ghost `icon` button, 28 points square.
fn action(
    t: &Theme,
    scope: &str,
    name: &str,
    label: &'static str,
    mark: &'static Icon,
    size: f32,
    on_press: impl Fn(&mut State, &mut rune::Tx) + 'static,
) -> El {
    el().key(format!("{scope}/{name}"))
        .role("button")
        .label(label)
        .help(label)
        .w(28.0)
        .h(28.0)
        .center()
        .hover_fill(t.raised)
        .keyboard_focus_only()
        .press_on_return()
        .on_press(move |s: &mut State, tx: &mut rune::Tx| on_press(s, tx))
        .child(icon(mark, size).color(t.muted))
}
