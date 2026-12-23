//! A search's text with the characters it matched picked out, the way the session list shows them (web's
//! `ui/match-text.tsx`): `bg-warn/30` behind them and ink on them.

use rune::tok::TextStyle;
use rune::{Color, El, Span, rich, text};

use crate::fuzzy::segments;
use crate::theme::Theme;

/// `words` in `font` and `ink`, with the character ranges `ranges` (offsets in characters, as `fuzzy` gives them) marked.
pub fn view(t: &Theme, words: &str, ranges: &[(usize, usize)], font: TextStyle, ink: Color) -> El {
    if ranges.is_empty() {
        return text(words.to_owned()).font(font).color(ink);
    }
    let mut at = 0;
    let mut spans = Vec::new();
    for part in segments(words, ranges) {
        let end = at + part.text.len();
        if part.hit {
            spans.push(Span::new(at, end).color(t.ink).bg(t.warn.alpha(0.3), 0.0));
        }
        at = end;
    }
    rich(words.to_owned(), spans).font(font).color(ink)
}
