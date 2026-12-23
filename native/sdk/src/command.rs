//! Web's `Command` (`components/ui/command.tsx`) as a popover's search list draws it and cmdk drives it: the search
//! box framed in the sunken fill, rows in the interface size, one of them marked (the first when the list changes,
//! the one under the pointer, the one the arrows reach), Enter in the box picking the marked one, and the empty
//! line.

use rune::{El, Key, KeyEvent, TextEdit, el, row, text, text_input};

use crate::theme::{Theme, text as type_};

/// Web's `CommandInput`: `px-3 py-2` around a sunken box with a soft edge.
pub fn search<S: 'static>(
    t: &Theme,
    edit: &TextEdit,
    key: &str,
    placeholder: &str,
    lens: impl Fn(&mut S) -> &mut TextEdit + 'static,
) -> El {
    el().w_full().px(12.0).py(8.0).child(
        text_input(edit, type_::INTERFACE)
            .key(key.to_owned())
            .label(placeholder.to_owned())
            .placeholder(placeholder.to_owned(), t.faint)
            .color(t.ink)
            .single_line()
            .w_full()
            .px(10.0)
            .py(6.0)
            .fill(t.sunken)
            .border(1.0, t.edge_soft)
            .on_edit(lens),
    )
}

/// What a key in the search box does to the list of `count` rows, the `marked` one lit.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    /// The arrows moved the mark, stopping at either end as cmdk does by default.
    Mark(usize),
    /// Enter picked the marked row.
    Pick(usize),
    /// Not the list's key: the box keeps it.
    Pass,
}

pub fn step(event: &KeyEvent, marked: usize, count: usize) -> Step {
    match event.key {
        Key::Down if count > 0 => Step::Mark((marked + 1).min(count - 1)),
        Key::Up if count > 0 => Step::Mark(marked.saturating_sub(1)),
        Key::Enter if marked < count => Step::Pick(marked),
        _ => Step::Pass,
    }
}

/// Web's `CommandItem`: `px-2 py-1.5 gap-2`, the raised fill while marked and half of it under the pointer; the
/// caller adds its press and moves the mark under the pointer.
pub fn item(t: &Theme, key: String, label: String, marked: bool) -> El {
    row()
        .key(key)
        .w_full()
        .px(8.0)
        .py(6.0)
        .gap(8.0)
        .center_y()
        .role("option")
        .label(label)
        .fill(if marked {
            t.raised
        } else {
            rune::Color::TRANSPARENT
        })
        .hover_fill(t.raised.alpha(0.5))
        .focusable(true)
        .keyboard_focus_only()
        .press_on_return()
}

/// An item's words, in the interface size and cut at the row's end.
pub fn words(t: &Theme, words: String) -> El {
    text(words)
        .font(type_::INTERFACE)
        .color(t.ink)
        .max_lines(1)
        .shrink()
        .min_w(0.0)
}

/// Web's `CommandEmpty`: `text-meta text-faint p-2`.
pub fn empty(t: &Theme, words: &str) -> El {
    text(words.to_owned())
        .font(type_::META)
        .color(t.faint)
        .px(8.0)
        .py(8.0)
}

#[cfg(test)]
mod tests {
    use rune::Mods;

    use super::*;

    fn press(key: Key, marked: usize, count: usize) -> Step {
        step(
            &KeyEvent {
                key,
                mods: Mods::default(),
            },
            marked,
            count,
        )
    }

    #[test]
    fn the_arrows_stop_at_the_ends_and_enter_picks_the_marked_row() {
        assert_eq!(press(Key::Down, 0, 3), Step::Mark(1));
        assert_eq!(press(Key::Down, 2, 3), Step::Mark(2));
        assert_eq!(press(Key::Up, 0, 3), Step::Mark(0));
        assert_eq!(press(Key::Enter, 1, 3), Step::Pick(1));
        assert_eq!(
            press(Key::Enter, 0, 0),
            Step::Pass,
            "an empty list picks nothing"
        );
        assert_eq!(press(Key::Down, 0, 0), Step::Pass);
        assert_eq!(press(Key::Tab, 0, 3), Step::Pass);
    }
}
