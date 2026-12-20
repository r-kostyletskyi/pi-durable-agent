//! A code block as web's `ui/markdown/code-block.tsx` draws it: its language or file above, a copy
//! button on the right, the code highlighted below. The code itself is `rune-kit`'s, drawn through a
//! Markdown fence so a tool's file and an answer's block are coloured by the same highlighter.

use rune::{El, Tx, col, el, icon, row, text};

use super::icons::{CHECK, COPY};
use super::markdown;
use crate::State;
use crate::theme::{Theme, text as type_};

/// How long the check mark stays after a copy.
const COPIED_FOR: f64 = 1.5;

/// The copy button that was pressed last, until its check mark goes.
pub struct Copied {
    pub id: String,
    pub until: f64,
}

/// What `id` copied last: the check shows while this holds.
pub fn is_copied(s: &State, id: &str) -> bool {
    s.copied.as_ref().is_some_and(|copied| copied.id == id)
}

fn copy(s: &mut State, tx: &mut Tx, id: &str, code: &str) {
    tx.copy(code);
    let until = tx.clock() + COPIED_FOR;
    s.copied = Some(Copied {
        id: id.to_owned(),
        until,
    });
    tx.wake_at_key(crate::COPIED, until);
}

/// The row above the code: `title` on the left, the copy button on the right.
pub fn header(t: &Theme, id: &str, title: &str, code: &str, copied: bool) -> El {
    let (id, code) = (id.to_owned(), code.to_owned());
    let (glyph, ink) = if copied {
        (&CHECK, t.ok)
    } else {
        (&COPY, t.faint)
    };
    let label = if copied { "Copied" } else { "Copy" };
    let button = el()
        .key(id.clone())
        .role("button")
        .label(label)
        .help(label)
        .w(28.0)
        .h(28.0)
        .center()
        .hover_fill(t.raised)
        .focusable(true)
        .press_on_return()
        .on_press(move |s: &mut State, tx: &mut Tx| copy(s, tx, &id, &code))
        .child(icon(glyph, 14.0).color(ink));
    row()
        .w_full()
        .h(32.0)
        .pl(12.0)
        .pr(6.0)
        .center_y()
        .fill(t.sunken)
        .border_sides([1.0, 1.0, 0.0, 1.0], t.edge_soft)
        .child(
            text(title.to_owned())
                .font(type_::CODE)
                .color(t.faint)
                .truncate()
                .grow(1.0)
                .shrink()
                .min_w(0.0),
        )
        .child(button)
}

/// Code with its header: a tool's file or output. `title` is its path, else its language.
pub fn view(s: &State, id: &str, title: &str, code: &str, lang: &str) -> El {
    let t = &s.theme;
    col()
        .w_full()
        .child(header(t, id, title, code, is_copied(s, id)))
        .child(markdown::code(t, id, code, lang))
}
