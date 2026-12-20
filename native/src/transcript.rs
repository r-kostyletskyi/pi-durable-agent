//! One conversation's transcript, read-only: the committed entries, then the answer streaming now.
//! Tool calls are one line each and successful results are not drawn; web's tool timeline and
//! folding are a later step.

use rune::tok::{self, type_};
use rune::{El, ScrollSpec, col, el, memo, text};
use rune_kit::{Markdown, MarkdownStyle};

use crate::conversation::Conversation;
use crate::protocol::{ClientBlock, ClientEntry};

pub fn view(c: &Conversation) -> El {
    let t = tok::theme(true);
    let style = MarkdownStyle::neutral(true);
    let entries = c.entries.iter().filter(|entry| drawn(entry)).map(|entry| {
        // Entries are immutable once sent: each one is built once and kept while it stays on screen.
        memo(format!("entry-{}", entry.id()), 0u8, || {
            entry_view(entry, &style)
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
                    .map(|(at, block)| block_view("live", at, block, &style)),
            )
        });
    let working = (c.live.busy && live.is_none())
        .then(|| text("Working…").font(type_::LABEL).color(t.text_secondary));
    let loading = c.session.is_none().then(|| {
        text("Loading the conversation…")
            .font(type_::BODY)
            .color(t.text_secondary)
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
                .py(12.0)
                .gap(14.0)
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

fn entry_view(entry: &ClientEntry, style: &MarkdownStyle) -> El {
    let t = tok::theme(true);
    match entry {
        ClientEntry::User { text: said, .. } => col()
            .w_full()
            .padding(12.0)
            .radius(10.0)
            .fill(t.card)
            .child(
                text(said.as_str())
                    .font(type_::BODY)
                    .color(t.text)
                    .w_full()
                    .wrap(),
            ),
        ClientEntry::Assistant { id, blocks, error } => {
            let error = error.as_deref().map(|error| {
                text(format!("Error: {error}"))
                    .wrap()
                    .font(type_::BODY)
                    .color(t.text_secondary)
            });
            let key = format!("e{id}");
            col()
                .w_full()
                .gap(8.0)
                .children(
                    blocks
                        .iter()
                        .enumerate()
                        .map(|(at, block)| block_view(&key, at, block, style)),
                )
                .children(error)
        }
        ClientEntry::ToolResult {
            name, text: output, ..
        } => text(format!(
            "{name} failed: {}",
            output.lines().next().unwrap_or("")
        ))
        .font(type_::LABEL)
        .color(t.text_secondary)
        .max_lines(2),
        ClientEntry::Compaction { .. } => text("Earlier context was summarized")
            .font(type_::LABEL)
            .color(t.text_secondary),
        ClientEntry::Other { .. } => el(),
    }
}

fn block_view(key: &str, at: usize, block: &ClientBlock, style: &MarkdownStyle) -> El {
    let t = tok::theme(true);
    match block {
        ClientBlock::Text { text: said, .. } => Markdown::new(said.as_str())
            .key(format!("{key}-{at}"))
            .render(style),
        ClientBlock::Thinking { .. } => text("Thought").font(type_::LABEL).color(t.text_secondary),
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
                .font(type_::LABEL.mono())
                .color(t.text_secondary)
                .max_lines(1)
        }
    }
}
