//! Words taken from an answer, set apart under a quote mark: above the composer while they are
//! written, and in the message once it is sent (web's `ui/quote.tsx`). A long one scrolls rather than
//! pushing the box it sits in.

use rune::{El, ScrollSpec, el, icon, row, text};

use super::icons::{QUOTE, X};
use crate::State;
use crate::theme::{Theme, text as type_};

/// What taking a quote back does.
pub type Remove = Box<dyn Fn(&mut State)>;

/// A name for a quote in keys: its words are what tells one from another, and a place in the list is not.
pub fn id_of(words: &str) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    words.hash(&mut hasher);
    hasher.finish()
}

/// Where the card takes up to ten lines of the quote before it scrolls.
const MAX_HEIGHT: f32 = 225.0;

/// A quote. `remove` is the composer's: it takes the quote back; in a message it is what was sent.
pub fn view(t: &Theme, key: &str, words: &str, remove: Option<Remove>) -> El {
    let button = remove.map(|remove| {
        el().key(format!("{key}/remove"))
            .role("button")
            .label("Remove the quote")
            .help("Remove the quote")
            .w(28.0)
            .h(28.0)
            .center()
            .hover_fill(t.raised)
            .focusable(true)
            .press_on_return()
            .on_press(move |s: &mut State| remove(s))
            .child(icon(&X, 14.0).color(t.faint))
    });
    row()
        .key(key.to_owned())
        .w_full()
        .gap(8.0)
        .py(6.0)
        .pr(4.0)
        .pl(8.0)
        .fill(t.panel)
        .border(1.0, t.edge_soft)
        .child(icon(&QUOTE, 14.0).color(t.faint).mt(2.0))
        .child(
            el().grow(1.0)
                .shrink()
                .min_w(0.0)
                .max_h(MAX_HEIGHT)
                .scroll(ScrollSpec::default())
                .child(
                    text(words.to_owned())
                        .font(type_::INTERFACE)
                        .color(t.muted)
                        .wrap_anywhere()
                        .w_full()
                        // Room on the right so a long line never ends under the scroll bar.
                        .pr(8.0),
                ),
        )
        .children(button)
}
