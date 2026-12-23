//! Web's `web/insert.ts`: where dictated words go in the message box. At the caret, with a space only where words
//! would touch, and a capital on a sentence's first word.

use std::ops::Range;

/// The box's new text and the caret after the words, a byte offset, when `words` replace `selected` of `value`.
pub fn insert(value: &str, selected: Range<usize>, words: &str) -> (String, usize) {
    let (before, after) = (&value[..selected.start], &value[selected.end..]);
    let start = if before.chars().last().is_some_and(|c| !c.is_whitespace()) {
        " "
    } else {
        ""
    };
    let end = match after.chars().next() {
        Some(c) if !c.is_whitespace() && !".,;:!?)".contains(c) => " ",
        _ => "",
    };
    // A sentence's first word starts with a capital, as whisper leaves some in lower case.
    let capital = before.trim().is_empty() || before.trim_end().ends_with(['.', '!', '?']);
    let mut chars = words.chars();
    let said = match chars.next() {
        Some(first) if capital => first.to_uppercase().chain(chars).collect(),
        _ => words.to_owned(),
    };
    let head = format!("{before}{start}{said}");
    let at = head.len();
    (format!("{head}{end}{after}"), at)
}

#[cfg(test)]
mod tests {
    use super::insert;

    fn at_end(value: &str, words: &str) -> String {
        insert(value, value.len()..value.len(), words).0
    }

    #[test]
    fn words_go_in_at_the_caret_with_a_space_only_where_words_would_touch() {
        assert_eq!(
            insert("Fix the now", 7..7, "bug"),
            ("Fix the bug now".to_owned(), 11),
            "the caret stays after the words"
        );
    }

    #[test]
    fn a_sentences_first_word_starts_with_a_capital() {
        assert_eq!(
            insert("", 0..0, "hello world"),
            ("Hello world".to_owned(), 11)
        );
        assert_eq!(at_end("Done. ", "hello world"), "Done. Hello world");
        assert_eq!(at_end("", "привіт"), "Привіт");
    }

    #[test]
    fn a_word_already_in_a_sentence_keeps_its_case() {
        assert_eq!(at_end("Pi ", "runs here"), "Pi runs here");
    }

    #[test]
    fn a_selection_is_replaced_and_nothing_is_added_before_the_punctuation_that_follows() {
        assert_eq!(
            insert("Fix the login bug, please", 8..17, "logout bug").0,
            "Fix the logout bug, please"
        );
    }

    #[test]
    fn words_at_the_end_of_a_full_box_are_separated_by_one_space() {
        assert_eq!(at_end("All set", "ship it"), "All set ship it");
    }
}
