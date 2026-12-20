//! Code drawn line by line, as web's `CodeText` draws it: highlighted in its language, with the interpreter code
//! inside it (a `python3 -c '…'` in a Bash command) in that code's own language, and a line that is all such code
//! marked with a rule and the panel's fill, as web's bash view marks it.

use std::ops::Range;

use rune::{El, Span, col, memo, row, text};
use rune_kit::syntax::Highlighter;

use crate::theme::{Theme, text as type_};

/// Code in another language inside a text, by byte range.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Embedded {
    pub range: Range<usize>,
    pub lang: String,
}

/// The byte offset of `units` UTF-16 code units into `text`, as JavaScript counts a string's length.
pub fn byte_of_utf16(text: &str, units: usize) -> usize {
    let mut counted = 0;
    for (at, character) in text.char_indices() {
        if counted >= units {
            return at;
        }
        counted += character.len_utf16();
    }
    text.len()
}

/// `text`'s colour spans: `lang`'s everywhere but inside `embedded`, where the embedded code's own language's are.
pub fn spans(t: &Theme, text: &str, lang: &str, embedded: &[Embedded]) -> Vec<Span> {
    let highlighter = Highlighter::builtin();
    let theme = t.syntax();
    let mut spans: Vec<Span> = highlighter
        .shared_spans(Some(lang), text, &theme, 0)
        .iter()
        .flat_map(|span| {
            // A span that runs into embedded code keeps only its parts outside it.
            let mut pieces = vec![span.clone()];
            for inner in embedded {
                pieces = pieces
                    .into_iter()
                    .flat_map(|piece| {
                        let (start, end) = (piece.start as usize, piece.end as usize);
                        if end <= inner.range.start || start >= inner.range.end {
                            return vec![piece];
                        }
                        let mut kept = Vec::new();
                        if start < inner.range.start {
                            kept.push(Span {
                                end: inner.range.start as u32,
                                ..piece.clone()
                            });
                        }
                        if end > inner.range.end {
                            kept.push(Span {
                                start: inner.range.end as u32,
                                ..piece
                            });
                        }
                        kept
                    })
                    .collect();
            }
            pieces
        })
        .collect();
    for inner in embedded {
        if let Some(code) = text.get(inner.range.clone()) {
            spans.extend(
                highlighter
                    .shared_spans(Some(&inner.lang), code, &theme, inner.range.start)
                    .iter()
                    .cloned(),
            );
        }
    }
    spans.sort_by_key(|span| span.start);
    spans
}

/// The lines of `text` with their spans, each line's spans counted from its own start, and whether the whole line
/// is embedded code.
fn lines<'a>(
    text: &'a str,
    spans: &[Span],
    embedded: &[Embedded],
) -> Vec<(&'a str, Vec<Span>, bool)> {
    let mut at = 0;
    text.split('\n')
        .map(|line| {
            let (start, end) = (at, at + line.len());
            at = end + 1;
            let own = spans
                .iter()
                .filter(|span| (span.start as usize) < end && (span.end as usize) > start)
                .map(|span| Span {
                    start: (span.start as usize).max(start) as u32 - start as u32,
                    end: (span.end as usize).min(end) as u32 - start as u32,
                    ..span.clone()
                })
                .collect();
            let marked = embedded
                .iter()
                .any(|inner| inner.range.start <= start && end <= inner.range.end);
            (line, own, marked)
        })
        .collect()
}

/// `code` highlighted, a line per row, memoized under `key`. `wrap` breaks a long line, as a panel's row does;
/// otherwise the caller scrolls it sideways, as a code block does.
pub fn view(t: &Theme, key: &str, code: &str, lang: &str, embedded: &[Embedded], wrap: bool) -> El {
    memo(key, (t.flavour, code, lang, embedded, wrap), || {
        let spans = spans(t, code, lang, embedded);
        col()
            .key(key.to_owned())
            .children(
                lines(code, &spans, embedded)
                    .into_iter()
                    .map(|(line, own, marked)| {
                        // An empty line keeps its height, as web's `min-h-lh` does.
                        let words = text(if line.is_empty() { " " } else { line }.to_owned())
                            .font(type_::CODE)
                            .color(t.ink)
                            .spans(own);
                        let words = if wrap { words.wrap_anywhere() } else { words };
                        if marked {
                            row()
                                .w_full()
                                .pl(12.0)
                                .fill(t.panel)
                                .border_sides([0.0, 0.0, 0.0, 2.0], t.command_run.alpha(0.5))
                                .child(words)
                        } else {
                            words
                        }
                    }),
            )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Flavour;

    #[test]
    fn a_utf16_offset_is_found_in_bytes() {
        let text = "é😀x";
        assert_eq!(byte_of_utf16(text, 0), 0);
        assert_eq!(byte_of_utf16(text, 1), 2);
        assert_eq!(byte_of_utf16(text, 3), 6);
        assert_eq!(byte_of_utf16(text, 9), text.len());
    }

    #[test]
    fn embedded_code_takes_its_own_colours_and_its_lines_are_marked() {
        let t = Theme::new(Flavour::Mocha);
        let text = "python3 - <<'PY'\nimport os\nPY";
        let start = text.find("import").unwrap();
        let inner = [Embedded {
            range: start..start + "import os".len(),
            lang: "python".to_owned(),
        }];
        let spans = spans(&t, text, "bash", &inner);
        // `import` is a Python keyword; as Bash it is a plain word.
        let keyword = spans
            .iter()
            .find(|span| span.start as usize == start)
            .and_then(|span| span.color);
        assert_eq!(keyword, Some(t.code_keyword));
        assert!(
            spans
                .iter()
                .filter(|span| (span.start as usize) < start + 9 && span.end as usize > start)
                .all(|span| span.start as usize >= start),
            "no Bash colour reaches into the Python"
        );
        let marked: Vec<bool> = lines(text, &spans, &inner)
            .into_iter()
            .map(|(_, _, marked)| marked)
            .collect();
        assert_eq!(marked, [false, true, false]);
    }
}
