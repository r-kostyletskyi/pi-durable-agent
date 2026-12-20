//! Pi's words as markdown, restyled from the theme's roles.

use rune::{El, memo};
use rune_kit::syntax::{Syntax, SyntaxTheme};
use rune_kit::{Markdown, MarkdownStyle};

use crate::theme::{Theme, text as type_, text::semibold};

/// Pi's words as web styles them: the roles for colour, `text-interface` for the body, and
/// code kinds mapped as `web/src/lib/highlight.ts` maps them.
fn style(t: &Theme) -> MarkdownStyle {
    let syntax = [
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
    );
    MarkdownStyle::neutral(t.flavour.dark())
        .text(t.ink)
        .muted(t.muted)
        .link(t.info)
        .body_font(type_::INTERFACE)
        .heading_color(t.ink)
        .heading_font(1, semibold(type_::HEADING))
        .heading_font(2, semibold(type_::SUBHEADING))
        .heading_font(3, semibold(type_::INTERFACE))
        .inline_code_bg(t.raised)
        .code_block(t.sunken, t.edge_soft)
        .code_block_radius(0.0)
        .table_radius(0.0)
        .code_block_font(type_::CODE)
        .code_block_text(t.ink)
        .plain_code_text(t.ink)
        .syntax_theme(syntax)
        .quote(t.edge, 2.0, 12.0, t.muted)
        .rule(t.edge_soft)
}

/// `text` as markdown under `key`. A finished text is built once and kept while it stays on screen;
/// one still arriving parses only its growing tail, which `rune-kit` does for the same key.
pub fn view(t: &Theme, key: &str, text: &str, streaming: bool) -> El {
    let build = || Markdown::new(text).key(key).render(&style(t));
    if streaming {
        build()
    } else {
        memo(key, (t.flavour, text), build)
    }
}
