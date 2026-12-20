//! What the person wrote, as web's `user-message.tsx` shows it: a `/skill:name` as a badge before the
//! request, and each `@path` as a mark in the words. A badge sits in the flow of web's paragraph; here
//! the `@path` is tinted text with a wash, and the skill a badge above the request.

use std::ops::Range;

use rune::{El, Span, col, rich, text};

use crate::theme::{Theme, text as type_};
use crate::transcript::badge::{Tone, badge};
use crate::ui::icons::LIGHTBULB;

/// `@path` after whitespace, anywhere in the text; the punctuation that ends a sentence is not part of the path.
/// Each is the byte range of the `@` and the path.
fn mentions(text: &str) -> Vec<Range<usize>> {
    let ends = |c: char| matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']');
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = text[from..].find('@').map(|at| from + at) {
        from = at + 1;
        if text[..at]
            .chars()
            .next_back()
            .is_some_and(|c| !c.is_whitespace())
        {
            continue;
        }
        let rest = &text[at + 1..];
        let path = rest
            .find(|c: char| c.is_whitespace() || c == '@')
            .map_or(rest, |end| &rest[..end])
            .trim_end_matches(ends);
        if !path.is_empty() {
            found.push(at..at + 1 + path.len());
            from = at + 1 + path.len();
        }
    }
    found
}

/// The words, with each `@path` marked.
fn with_files(t: &Theme, words: &str) -> El {
    let spans: Vec<Span> = mentions(words)
        .into_iter()
        .map(|at| {
            Span::new(at.start, at.end)
                .color(t.info)
                .bg(t.info.alpha(0.15), 2.0)
        })
        .collect();
    let base = if spans.is_empty() {
        text(words.to_owned())
    } else {
        rich(words.to_owned(), spans)
    };
    base.font(type_::INTERFACE).color(t.ink).wrap().w_full()
}

/// A message that starts with `/skill:name` shows the skill as a badge, then the request.
pub fn view(t: &Theme, words: &str) -> Option<El> {
    let skill = words.trim().strip_prefix("/skill:").and_then(|rest| {
        let (name, request) = rest
            .split_once(char::is_whitespace)
            .map_or((rest, ""), |(name, request)| (name, request.trim_start()));
        (!name.is_empty()).then_some((name, request))
    });
    match skill {
        Some((name, request)) => Some(
            col()
                .w_full()
                .items_start()
                .gap(6.0)
                .child(badge(t, Tone::Warn, name, Some(&LIGHTBULB), true))
                .children((!request.is_empty()).then(|| with_files(t, request))),
        ),
        None => (!words.is_empty()).then(|| with_files(t, words)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Vec<&str> {
        mentions(text).into_iter().map(|at| &text[at]).collect()
    }

    #[test]
    fn a_mention_is_an_at_sign_after_whitespace_and_a_path_without_the_punctuation_that_ends_a_sentence()
     {
        assert_eq!(found("look at @web/src/app.tsx."), ["@web/src/app.tsx"]);
        // `(@b.ts)`: the mark needs whitespace before it, as in web.
        assert_eq!(found("@a.ts and (@b.ts), then @c?"), ["@a.ts", "@c"]);
        assert_eq!(found("mail me@home or @ alone or @@x"), Vec::<&str>::new());
        assert_eq!(found("привіт @файл.rs!"), ["@файл.rs"]);
    }
}
