//! Pi's words as markdown, restyled from the theme's roles.

use rune::{El, SelectionChange, Tx, col, memo};
use rune_kit::syntax::{Syntax, SyntaxTheme};
use rune_kit::{Markdown, MarkdownStyle};

use super::code_block;
use crate::State;
use crate::theme::{Theme, text as type_, text::semibold};
use crate::transcript::selection_quote;

/// Pi's words as web styles them: the roles for colour, `text-interface` for the body, and
/// code kinds mapped as `web/src/lib/highlight.ts` maps them.
pub fn syntax_theme(t: &Theme) -> SyntaxTheme {
    [
        (Syntax::Keyword, t.code_keyword),
        (Syntax::String, t.code_string),
        (Syntax::Comment, t.code_comment),
        (Syntax::Number, t.code_constant),
        (Syntax::Type, t.code_constant),
        (Syntax::Function, t.code_function),
        (Syntax::Parameter, t.code_parameter),
        (Syntax::Attribute, t.code_parameter),
        (Syntax::Punctuation, t.code_punctuation),
        (Syntax::Operator, t.code_punctuation),
        (Syntax::Property, t.ink),
        (Syntax::Variable, t.ink),
        (Syntax::Regex, t.ink),
        (Syntax::Heading, t.ink),
        (Syntax::Link, t.info),
        (Syntax::Inserted, t.ok),
        (Syntax::Deleted, t.danger),
    ]
    .into_iter()
    .fold(
        SyntaxTheme::neutral(t.flavour.dark()),
        |theme, (kind, color)| theme.with(kind, color),
    )
}

/// The width of the transcript's text column less `inset`, what the block keeps around its text, or
/// `None` before the transcript has reported its width. Tables fit to it, as web's wrap in theirs.
fn column(s: &State, inset: f32) -> Option<f32> {
    let viewport = s.viewport.0;
    (viewport > 0.0).then(|| (viewport - 32.0).min(s.width.column().unwrap_or(f32::MAX)) - inset)
}

fn style(t: &Theme, column: Option<f32>) -> MarkdownStyle {
    let style = MarkdownStyle::neutral(t.flavour.dark())
        .text(t.ink)
        // Its list markers: web's `marker:text-faint`.
        .muted(t.faint)
        .link(t.info)
        .body_font(type_::PROSE)
        .heading_color(t.ink)
        .heading_font(1, semibold(type_::HEADING))
        .heading_font(2, semibold(type_::SUBHEADING))
        .heading_font(3, semibold(type_::PROSE))
        // Web's blocks are 12 apart (`gap-3`); a heading adds its `mt-2` or `mt-1`.
        .paragraph_margin(0.0, 12.0)
        .heading_margin(1, 20.0, 12.0)
        .heading_margin(2, 20.0, 12.0)
        .heading_margin(3, 16.0, 12.0)
        .heading_margin(4, 12.0, 12.0)
        .code_margin(12.0, 12.0)
        .list(20.0, 4.0)
        .list_markers_outside(true)
        .inline_code_font(0.88, 400.0)
        .inline_code_bg(t.raised)
        // Web's `px-1`; the kit's chip is rounded and not as tall as web's, which has no setting (README).
        .inline_code_pad(4.0)
        // Web's `Table`: a square soft frame, the panel role under the header, 12 and 6 points in a cell,
        // and the whole width of the column.
        .table(t.edge_soft, t.panel)
        .table_header_text(t.ink)
        .table_cell_padding(12.0, 6.0)
        .table_tabular_figures(false)
        .table_full_width(true)
        .code_block(t.sunken, t.edge_soft)
        .code_block_radius(0.0)
        .table_radius(0.0)
        .code_block_font(type_::CODE)
        .code_block_text(t.ink)
        .plain_code_text(t.ink)
        .syntax_theme(syntax_theme(t))
        .quote(t.edge, 2.0, 12.0, t.muted)
        .rule(t.edge_soft);
    match column {
        Some(width) => style.text_width(width),
        None => style,
    }
}

/// A fence long enough that nothing in `code` closes it.
fn fence(code: &str, lang: &str) -> String {
    let mut run = 0;
    let longest = code
        .chars()
        .map(|c| {
            run = if c == '`' { run + 1 } else { 0 };
            run
        })
        .max()
        .unwrap_or(0);
    let ticks = "`".repeat(longest.max(2) + 1);
    // A file ends with a newline the fence supplies itself.
    let code = code.strip_suffix('\n').unwrap_or(code);
    format!("{ticks}{lang}\n{code}\n{ticks}")
}

/// `code` as a highlighted block, with no frame of its own: `ui::code_block` puts one on.
pub fn code(t: &Theme, key: &str, code: &str, lang: &str) -> El {
    memo(key, (t.flavour, code, lang), || {
        Markdown::new(fence(code, lang))
            .key(key)
            .scroll_wide(true)
            .render(&style(t, None))
    })
}

/// The words of an answer, or a compaction's summary, as markdown under `key`. A finished text is built
/// once and kept while it stays on screen; one still arriving parses only its growing tail, which
/// `rune-kit` does for the same key. `quotable` text can be selected, and the selection offered to quote.
pub fn view(s: &State, key: &str, text: &str, streaming: bool, quotable: bool, inset: f32) -> El {
    let t = &s.theme;
    let column = column(s, inset);
    // The copy button that shows its check is part of the block it is in: the version says so.
    let copied = s
        .copied
        .as_ref()
        .map(|copied| copied.id.as_str())
        .filter(|id| id.starts_with(key));
    let build = || {
        let (theme, prefix) = (*t, key.to_owned());
        let held = copied.map(str::to_owned);
        let mut markdown = Markdown::new(text)
            .key(key)
            .scroll_wide(true)
            .code_frame_key((t.flavour, &held))
            .code_frame(move |card, block| {
                let id = format!("{prefix}/code-{}", block.index);
                let title = block
                    .language
                    .filter(|lang| !lang.is_empty())
                    .unwrap_or("text");
                // The button's own id is what `State::copied` holds.
                let copy = format!("{id}/copy");
                let copied = held.as_deref() == Some(copy.as_str());
                col()
                    .key(id)
                    .w_full()
                    .child(code_block::header(
                        &theme,
                        &copy,
                        title,
                        block.source,
                        copied,
                    ))
                    .child(card)
            });
        if quotable {
            markdown = markdown.selectable(true);
        }
        let view = markdown.render(&style(t, column));
        if !quotable {
            return view;
        }
        let from = key.to_owned();
        view.on_selection_change(
            move |s: &mut State, change: &SelectionChange, tx: &mut Tx| {
                selection_quote::picked(s, &from, change, tx);
            },
        )
    };
    if streaming {
        build()
    } else {
        memo(
            key,
            (t.flavour, text, quotable, copied, column.map(f32::to_bits)),
            build,
        )
    }
}
