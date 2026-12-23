//! The session search (web's `use-session-search.ts` and the field the sidebar header shows): the button opens a field
//! over the header, what is typed narrows the list by `fuzzy` over the sessions and their folders, Escape or the X closes
//! it and the keyboard goes back to the button.

use rune::{El, Key, KeyEvent, TextEdit, Tx, el, icon, row, text_input};

use crate::State;
use crate::theme::text as type_;
use crate::ui::icon_button::{self, ICON_SM};
use crate::ui::icons::{SEARCH, X};

/// The button in the header that opens it, which Escape returns to.
pub const BUTTON: &str = "search";
const FIELD: &str = "search-box";
/// Web's `left-5` and `size-3.5` for the icon in the field, and its padding.
const ICON: f32 = 14.0;

/// Opens the field and puts the caret in it; what was typed before is not kept.
pub fn start(s: &mut State, tx: &mut Tx) {
    s.sessions.search.open = true;
    tx.focus(FIELD, true);
}

/// Closes the field and forgets the query: the whole list is back.
pub fn stop(s: &mut State) {
    s.sessions.search.open = false;
    s.sessions.search.query = TextEdit::default();
}

fn stop_and_return(s: &mut State, tx: &mut Tx) {
    stop(s);
    tx.focus(BUTTON, true);
}

/// The field, over the whole header while a search is on.
pub fn overlay(s: &State) -> Option<El> {
    if !s.sessions.search.open {
        return None;
    }
    let t = &s.theme;
    let field = text_input(&s.sessions.search.query, type_::UI)
        .key(FIELD)
        .label("Search sessions and folders")
        .placeholder("Search sessions and folders", t.faint)
        .color(t.ink)
        .single_line()
        .w_full()
        .on_edit(|s: &mut State| &mut s.sessions.search.query)
        // The key is this field's: it must not also close the sheet the list is in.
        .on_key_preview(|s: &mut State, event: &KeyEvent, tx: &mut Tx| {
            if event.key == Key::Escape {
                stop_and_return(s, tx);
                return true;
            }
            false
        });
    Some(
        row()
            .key("search")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(t.panel)
            .px(12.0)
            .py(8.0)
            .gap(0.0)
            .center_y()
            .child(
                row()
                    .grow(1.0)
                    .h_full()
                    .px(8.0)
                    .gap(8.0)
                    .center_y()
                    .border(1.0, t.edge_soft)
                    .focus_within_ring(1.0, -1.0, t.accent)
                    .child(icon(&SEARCH, ICON).color(t.faint))
                    .child(field),
            )
            .child(el().w(4.0))
            .child(
                icon_button::view(t, "search-close", "Close search", &X, ICON_SM, None)
                    .on_press(|s: &mut State, tx: &mut Tx| stop_and_return(s, tx)),
            ),
    )
}
