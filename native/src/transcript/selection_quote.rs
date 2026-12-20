//! The Quote button that follows a selection inside an answer (web's `selection-quote.tsx`): above
//! it, or below when the top of the window has no room. A press takes the words to the composer.

use rune::{Cx, El, SelectionChange, Tx, icon, row, text};

use crate::State;
use crate::theme::{Theme, text as type_};
use crate::ui::icons::QUOTE;

/// Words selected in an answer, and the answer that holds them.
pub struct Picked {
    pub from: String,
    pub text: String,
}

const GAP: f32 = 8.0;
/// The bar's own size: its width until it has been measured, so it never leaves the window on the right.
const WIDTH: f32 = 88.0;
const HEIGHT: f32 = 32.0;
/// The height below which there is no room above the selection.
const TOP: f32 = 56.0;

/// What the answer `from` says about its selection: the words, or that it has none.
pub fn picked(s: &mut State, from: &str, change: &SelectionChange, tx: &mut Tx) {
    let words = change
        .selection()
        .map(|selection| selection.text().trim().to_owned())
        .filter(|words| !words.is_empty());
    match words {
        Some(text) => {
            s.picked = Some(Picked {
                from: from.to_owned(),
                text,
            });
        }
        // Another answer may already hold the selection this one let go of.
        None if s.picked.as_ref().is_some_and(|held| held.from == from) => s.picked = None,
        None => tx.live_only(),
    }
}

fn quote(s: &mut State, tx: &mut Tx) {
    let Some(picked) = s.picked.take() else {
        return;
    };
    if let Some(session) = s.current {
        s.quotes.add(session, &picked.text);
    }
    tx.clear_text_selection();
    tx.focus("draft", true);
}

/// Where the bar goes for a selection whose lines are `rects` (`[x, y, w, h]` in window points): at the
/// right end of the words and above them, or below them when the top of the window has no room.
fn place(rects: &[[f32; 4]], window: (f32, f32)) -> Option<(f32, f32)> {
    let (first, last) = (rects.first()?, rects.last()?);
    let top = rects.iter().map(|r| r[1]).fold(first[1], f32::min);
    let bottom = rects
        .iter()
        .map(|r| r[1] + r[3])
        .fold(last[1] + last[3], f32::max);
    let right = rects.iter().map(|r| r[0] + r[2]).fold(0.0, f32::max);
    // Scrolled out of the window: there is nothing left to point at.
    if bottom < 0.0 || top > window.1 {
        return None;
    }
    let y = if top < TOP {
        bottom + GAP
    } else {
        top - GAP - HEIGHT
    };
    Some(((right + GAP).min(window.0 - GAP - WIDTH).max(GAP), y))
}

pub fn bar(s: &State, cx: &Cx<State>) -> Option<El> {
    s.picked.as_ref()?;
    let t: &Theme = &s.theme;
    let (x, y) = place(&cx.selection_rects(), cx.window_size())?;
    Some(
        t.float(
            row()
                .key("quote-bar")
                .absolute(x, y)
                .h(HEIGHT)
                .fill(t.panel)
                .border(1.0, t.edge),
        )
        .child(
            row()
                .key("quote")
                .role("button")
                .label("Quote")
                .help("Quote this in the composer")
                .px(8.0)
                .gap(6.0)
                .center_y()
                .hover_fill(t.raised)
                // A press must leave the selection alone, or the words are gone before they are read.
                .keeps_text_selection()
                .press_on_return()
                .on_press(quote)
                .child(icon(&QUOTE, 14.0).color(t.accent))
                .child(text("Quote").font(type_::UI).color(t.ink)),
        ),
    )
}
