//! One conversation's transcript, read-only: the committed entries, then the answer streaming now.
//! Tool calls are one line each and successful results are not drawn; web's tool timeline and
//! folding are a later step.

use rune::{El, ScrollSpec, col, el, memo, row, text};
use rune_kit::syntax::{Syntax, SyntaxTheme};
use rune_kit::{Markdown, MarkdownStyle};

use crate::State;
use crate::protocol::{ClientBlock, ClientEntry};
use crate::theme::{STRIPE, Theme, text as type_, text::semibold};

/// Pi's words as web styles them: the roles for colour, `text-interface` for the body, and
/// code kinds mapped as `web/src/lib/highlight.ts` maps them.
fn markdown_style(t: &Theme) -> MarkdownStyle {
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

pub fn view(s: &State) -> El {
    let (t, c) = (&s.theme, &s.conversation);
    let style = markdown_style(t);
    let entries = c.entries.iter().filter(|entry| drawn(entry)).map(|entry| {
        // Entries are immutable once sent: each one is built once and kept while it stays on screen.
        memo(format!("entry-{}", entry.id()), t.flavour, || {
            entry_view(entry, t, &style)
        })
    });
    let live = c
        .live
        .blocks
        .as_deref()
        .filter(|blocks| !blocks.is_empty())
        .map(|blocks| {
            col().key("live").w_full().gap(8.0).children(
                blocks
                    .iter()
                    .enumerate()
                    .map(|(at, block)| block_view("live", at, block, t, &style)),
            )
        });
    let working =
        (c.live.busy && live.is_none()).then(|| text("Working…").font(type_::META).color(t.faint));
    let loading = c.session.is_none().then(|| {
        text("Loading the conversation…")
            .font(type_::INTERFACE)
            .color(t.faint)
    });
    col()
        .key("transcript")
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: true })
        .child(
            col()
                .w_full()
                .px(16.0)
                .py(16.0)
                .gap(12.0)
                .children(loading)
                .children(entries)
                .children(live)
                .children(working),
        )
}

fn drawn(entry: &ClientEntry) -> bool {
    !matches!(
        entry,
        ClientEntry::ToolResult {
            is_error: false,
            ..
        } | ClientEntry::Other { .. }
    )
}

fn entry_view(entry: &ClientEntry, t: &Theme, style: &MarkdownStyle) -> El {
    match entry {
        // Web's user message: a panel with the accent stripe down its left edge.
        ClientEntry::User { text: said, .. } => row()
            .w_full()
            .fill(t.panel)
            .child(el().w(STRIPE).fill(t.accent))
            .child(
                text(said.as_str())
                    .font(type_::INTERFACE)
                    .color(t.ink)
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0)
                    .wrap()
                    .pl(13.0)
                    .pr(12.0)
                    .py(8.0),
            ),
        ClientEntry::Assistant { id, blocks, error } => {
            let error = error.as_deref().map(|error| {
                text(format!("Error: {error}"))
                    .wrap()
                    .font(type_::INTERFACE)
                    .color(t.danger)
            });
            let key = format!("e{id}");
            col()
                .w_full()
                .gap(8.0)
                .children(
                    blocks
                        .iter()
                        .enumerate()
                        .map(|(at, block)| block_view(&key, at, block, t, style)),
                )
                .children(error)
        }
        ClientEntry::ToolResult {
            name, text: output, ..
        } => text(format!(
            "{name} failed: {}",
            output.lines().next().unwrap_or("")
        ))
        .font(type_::CODE)
        .color(t.danger)
        .max_lines(2),
        ClientEntry::Compaction { .. } => text("Earlier context was summarized")
            .font(type_::META)
            .color(t.muted),
        ClientEntry::Other { .. } => el(),
    }
}

fn block_view(key: &str, at: usize, block: &ClientBlock, t: &Theme, style: &MarkdownStyle) -> El {
    match block {
        ClientBlock::Text { text: said, .. } => Markdown::new(said.as_str())
            .key(format!("{key}-{at}"))
            .render(style),
        ClientBlock::Thinking { .. } => text("Thought").font(type_::META).color(t.muted),
        ClientBlock::ToolCall { name, args, .. } => {
            // The argument a person reads a call by: the command, the file, the address, the query.
            let subject = args
                .as_ref()
                .and_then(|args| {
                    ["command", "path", "url", "query"]
                        .iter()
                        .find_map(|field| args.get(field)?.as_str())
                })
                .unwrap_or("");
            text(format!("{name}  {}", subject.lines().next().unwrap_or("")))
                .font(type_::CODE)
                .color(t.muted)
                .max_lines(1)
        }
    }
}
