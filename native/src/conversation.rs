//! What the transcript holds, kept in step with the server: the reducer of `GET /api/events`, ported
//! from `web/src/lib/conversation-state.ts`. Entries are immutable and the log only grows, so they are
//! an upsert by id; entries the server's window has dropped stay, so a long session keeps its start.

use crate::protocol::{ClientBlock, ClientEntry, ClientLive, ServerEvent};

#[derive(Default)]
pub struct Conversation {
    /// The session the held entries belong to; `None` until its `hello`.
    pub session: Option<u64>,
    pub entries: Vec<ClientEntry>,
    pub live: ClientLive,
}

impl Conversation {
    pub fn apply(&mut self, event: ServerEvent) {
        match event {
            ServerEvent::Hello {
                session,
                entries,
                live,
                ..
            } => {
                // A reconnect repeats hello for the session on screen with only the newest page: keep the rest.
                if self.session != Some(session) {
                    self.entries.clear();
                }
                self.session = Some(session);
                merge(&mut self.entries, entries);
                self.live = live;
            }
            ServerEvent::Entries { entries } => merge(&mut self.entries, entries),
            ServerEvent::Live { live } => {
                let blocks = live
                    .blocks
                    .map(|incoming| with_blocks(self.live.blocks.as_deref(), incoming));
                self.live = ClientLive { blocks, ..live };
            }
            ServerEvent::Other => {}
        }
    }
}

/// Adds or replaces by id, keeping the log's order: ids are minted in commit order.
fn merge(held: &mut Vec<ClientEntry>, incoming: Vec<ClientEntry>) {
    for entry in incoming {
        match held.binary_search_by_key(&entry.id(), ClientEntry::id) {
            Ok(at) => held[at] = entry,
            Err(at) => held.insert(at, entry),
        }
    }
}

/// The blocks a `live` frame leaves: a block carrying only its end gets the start the screen held
/// at its position, and a tool call without `args` keeps those of the same call held there.
fn with_blocks(held: Option<&[ClientBlock]>, incoming: Vec<ClientBlock>) -> Vec<ClientBlock> {
    let known = |at: usize| held.and_then(|blocks| blocks.get(at));
    incoming
        .into_iter()
        .enumerate()
        .map(|(at, block)| match (block, known(at)) {
            (ClientBlock::Text { text, from }, Some(ClientBlock::Text { text: before, .. }))
                if from > 0 =>
            {
                ClientBlock::Text {
                    text: start(before, from) + &text,
                    from: 0,
                }
            }
            (
                ClientBlock::Thinking { text, from },
                Some(ClientBlock::Thinking { text: before, .. }),
            ) if from > 0 => ClientBlock::Thinking {
                text: start(before, from) + &text,
                from: 0,
            },
            (
                ClientBlock::ToolCall {
                    id,
                    name,
                    args: None,
                },
                Some(ClientBlock::ToolCall { id: same, args, .. }),
            ) if *same == id => ClientBlock::ToolCall {
                id,
                name,
                args: args.clone(),
            },
            (block, _) => block,
        })
        .collect()
}

/// The first `from` UTF-16 code units of `text`: the offset is JavaScript's `String.slice`.
fn start(text: &str, from: usize) -> String {
    let mut units = 0;
    let end = text
        .char_indices()
        .find(|(_, c)| {
            units += c.len_utf16();
            units > from
        })
        .map_or(text.len(), |(at, _)| at);
    text[..end].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(json: &str) -> ServerEvent {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn entries_merge_by_id_in_order_and_a_reconnect_keeps_older_ones() {
        let mut c = Conversation::default();
        c.apply(event(r#"{"type":"hello","session":7,"more":false,"model":"m","live":{"busy":false,"usage":{"input":0,"output":0,"cost":0}},"entries":[{"id":1,"kind":"user","text":"hi"},{"id":3,"kind":"other","entryKind":"x"}]}"#));
        c.apply(event(r#"{"type":"entries","session":7,"entries":[{"id":2,"kind":"assistant","blocks":[{"type":"text","text":"yo"}]}]}"#));
        // The same session again, with only its newest page.
        c.apply(event(r#"{"type":"hello","session":7,"more":true,"model":"m","live":{"busy":true,"usage":{"input":0,"output":0,"cost":0}},"entries":[{"id":4,"kind":"toolResult","callId":"c","name":"bash","text":"ok","isError":false}]}"#));

        assert_eq!(
            c.entries.iter().map(ClientEntry::id).collect::<Vec<_>>(),
            [1, 2, 3, 4]
        );
        assert!(c.live.busy);

        c.apply(event(r#"{"type":"hello","session":8,"more":false,"model":"m","live":{"busy":false,"usage":{"input":0,"output":0,"cost":0}},"entries":[{"id":9,"kind":"compaction","summary":"s"}]}"#));
        assert_eq!(
            c.entries.iter().map(ClientEntry::id).collect::<Vec<_>>(),
            [9]
        );
    }

    #[test]
    fn a_live_frame_appends_text_by_its_offset_and_keeps_tool_args_it_leaves_out() {
        let mut c = Conversation::default();
        c.apply(event(r#"{"type":"live","session":1,"live":{"busy":true,"usage":{"input":0,"output":0,"cost":0},"blocks":[{"type":"text","text":"Привіт, s"},{"type":"toolCall","id":"a","name":"bash","args":{"command":"ls"}}]}}"#));
        // `from` counts UTF-16 units: "Привіт, s" is 9 of them; 8 keeps "Привіт, ".
        c.apply(event(r#"{"type":"live","session":1,"live":{"busy":true,"usage":{"input":0,"output":0,"cost":0},"blocks":[{"type":"text","text":"світ","from":8},{"type":"toolCall","id":"a","name":"bash"}]}}"#));

        let blocks = c.live.blocks.as_deref().unwrap();
        assert_eq!(
            blocks[0],
            ClientBlock::Text {
                text: "Привіт, світ".into(),
                from: 0
            }
        );
        assert!(
            matches!(&blocks[1], ClientBlock::ToolCall { args: Some(args), .. } if args["command"] == "ls")
        );

        c.apply(event(r#"{"type":"live","session":1,"live":{"busy":false,"usage":{"input":0,"output":0,"cost":0}}}"#));
        assert_eq!(c.live.blocks, None);
    }
}
