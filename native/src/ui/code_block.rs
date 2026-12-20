//! A code block as web's `ui/markdown/code-block.tsx` draws it: its language or file above, a copy
//! button on the right, the code highlighted below. The code itself is `rune-kit`'s, drawn through a
//! Markdown fence so a tool's file and an answer's block are coloured by the same highlighter.

use rune::{El, Tx, col, icon, row, text};

use super::icon_button::{self, ICON};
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
    let button = if copied {
        // The check keeps the success colour for the 1.5 s it shows.
        let check = icon(&CHECK, 16.0).color(t.ok);
        icon_button::with(t, &id, "Copied", check, ICON, None)
    } else {
        icon_button::view(t, &id, "Copy", &COPY, ICON, None)
    }
    .on_press(move |s: &mut State, tx: &mut Tx| copy(s, tx, &id, &code));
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

/// A body drawn elsewhere (`sdk::code::view`) in a code block's frame: web's `CodeBlock` around its own lines.
pub fn framed(s: &State, id: &str, title: &str, code: &str, body: El) -> El {
    let t = &s.theme;
    col()
        .w_full()
        .child(header(t, id, title, code, is_copied(s, id)))
        .child(
            col()
                .w_full()
                .fill(t.sunken)
                .border(1.0, t.edge_soft)
                .scroll_x()
                .child(col().px(12.0).py(10.0).child(body)),
        )
}

/// Code with its header: a tool's file or output. `title` is its path, else its language.
pub fn view(s: &State, id: &str, title: &str, code: &str, lang: &str) -> El {
    let t = &s.theme;
    col()
        .w_full()
        .child(header(t, id, title, code, is_copied(s, id)))
        .child(markdown::code(t, id, code, lang))
}
