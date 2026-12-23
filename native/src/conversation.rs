//! What the transcript holds, kept in step with the server: the reducer of `GET /api/events`, ported
//! from `web/src/lib/conversation-state.ts`. Entries are immutable and the log only grows, so they are
//! an upsert by id; entries the server's window has dropped stay, so a long session keeps its start.

use rune::machine::{Attempt, Seq};

use crate::paging::{self, Effect, Event, Older};
use crate::protocol::{ClientBlock, ClientEntry, ClientHistory, ClientLive, ServerEvent};
use crate::turns::{self, Span, Start};

/// What a page that landed asks of the screen.
pub struct Landed {
    /// A row to keep where it shows across the commit.
    pub keep: Option<String>,
}

#[derive(Default)]
pub struct Conversation {
    /// The session the held entries belong to; `None` until its `hello`.
    pub session: Option<u64>,
    pub entries: Vec<ClientEntry>,
    pub live: ClientLive,
    /// Where each turn lives in `entries`, kept for as long as the entries stand.
    spans: Vec<Span>,
    /// Whether, and how, the entries above the oldest are asked for.
    pub older: Older,
    seq: Seq,
}

impl Conversation {
    pub fn apply(&mut self, event: ServerEvent) {
        match event {
            ServerEvent::Hello {
                session,
                entries,
                live,
                more,
            } => {
                let same = self.session == Some(session);
                // A reconnect repeats hello for the session on screen with only the newest page: keep the rest.
                if !same {
                    self.entries.clear();
                }
                self.session = Some(session);
                paging::step(&mut self.seq, &mut self.older, Event::Hello { same, more });
                self.merge(entries);
                // `hello` carries the queue and the status whole, and leaves them out when empty.
                self.live = ClientLive {
                    queued: Some(live.queued.unwrap_or_default()),
                    status: Some(live.status.unwrap_or_default()),
                    ..live
                };
            }
            ServerEvent::Entries { entries } => self.merge(entries),
            ServerEvent::Live { live } => {
                let blocks = live
                    .blocks
                    .map(|incoming| with_blocks(self.live.blocks.as_deref(), incoming));
                // A queue or status a `live` frame leaves out is unchanged since the last one.
                let queued = live.queued.or_else(|| self.live.queued.take());
                let status = live.status.or_else(|| self.live.status.take());
                let revision = live.revision.or(self.live.revision);
                self.live = ClientLive {
                    blocks,
                    queued,
                    status,
                    revision,
                    ..live
                };
            }
            ServerEvent::ExtensionNotice { .. } | ServerEvent::Other => {}
        }
    }

    fn merge(&mut self, incoming: Vec<ClientEntry>) {
        merge(&mut self.entries, incoming);
        self.spans = turns::spans(&self.entries);
    }

    /// The transcript stands near its top, `now` seconds on the clock: the oldest entry's id and the
    /// attempt to fetch the page above it with, when one should be asked for now.
    pub fn near_top(&mut self, by_user: bool, now: f64) -> Option<(u64, Attempt)> {
        let before = self.entries.first()?.id();
        paging::step(
            &mut self.seq,
            &mut self.older,
            Event::NearTop { by_user, now },
        )
        .into_iter()
        .next()
        .map(|Effect::Fetch(attempt)| (before, attempt))
    }

    /// The answer to a fetch: a page goes in front of the entries, in the log's order. `None`: it
    /// answered an attempt no longer held and was dropped.
    pub fn landed(
        &mut self,
        attempt: Attempt,
        page: Result<ClientHistory, String>,
        now: f64,
    ) -> Option<Landed> {
        if self.older != Older::Loading(attempt) {
            return None;
        }
        let mut keep = None;
        let event = match page {
            Ok(page) => {
                // A hello cut inside a turn starts with an answer, keyed `t0`; the page brings its message
                // and the turn is keyed by it from then on, so the row the reader may be looking at is
                // replaced. The turn after it keeps its key: hold that one where it is.
                if let [
                    Span {
                        start: Start::Answer,
                        ..
                    },
                    next,
                    ..,
                ] = self.spans[..]
                {
                    keep = Some(next.key());
                }
                let more = page.more;
                self.merge(page.entries);
                Event::Landed { attempt, more }
            }
            Err(_) => Event::Missed { attempt, now },
        };
        paging::step(&mut self.seq, &mut self.older, event);
        Some(Landed { keep })
    }

    /// How many turns the transcript has: a streamed answer with nothing before it is one.
    pub fn turn_count(&self) -> usize {
        self.spans
            .len()
            .max(usize::from(self.live.blocks.is_some()))
    }

    /// Turn `at`, and whether it is the newest.
    pub fn span(&self, at: usize) -> (Span, bool) {
        let span = self.spans.get(at).copied().unwrap_or(Span::ORPHAN);
        (span, at + 1 >= self.turn_count())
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
    use crate::paging::Older;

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

    #[test]
    fn a_live_frame_without_a_queue_or_status_leaves_them_and_an_empty_list_clears_them() {
        let queue = r#""queued":[{"id":4,"mode":"followUp","text":"later","files":[{"name":"a.png","path":"/u/a.png","size":3,"image":true}]},{"id":5,"mode":"steer","text":"now","author":{"name":"Scout"}}]"#;
        let status = r#""status":[{"source":"ctx","slot":"composer","text":"12%","label":"ctx","meter":{"fill":0.12},"title":"Context"}]"#;
        let mut c = Conversation::default();
        c.apply(event(&format!(
            r#"{{"type":"hello","session":1,"more":false,"live":{{"busy":true,{queue},{status}}},"entries":[]}}"#
        )));
        assert_eq!(c.live.queued().len(), 2);
        assert_eq!(c.live.queued()[0].files[0].name, "a.png");
        assert_eq!(c.live.queued()[1].author.as_ref().unwrap().name, "Scout");
        assert_eq!(c.live.status()[0].meter.as_ref().unwrap().fill, 0.12);

        c.apply(event(r#"{"type":"live","session":1,"live":{"busy":true}}"#));
        assert_eq!(c.live.queued().len(), 2, "absent means unchanged");
        assert_eq!(c.live.status().len(), 1);

        c.apply(event(
            r#"{"type":"live","session":1,"live":{"busy":true,"queued":[],"status":[]}}"#,
        ));
        assert!(c.live.queued().is_empty() && c.live.status().is_empty());

        // `hello` leaves them out when empty: that is empty, not unchanged.
        c.apply(event(&format!(
            r#"{{"type":"live","session":1,"live":{{"busy":true,{queue}}}}}"#
        )));
        c.apply(event(
            r#"{"type":"hello","session":1,"more":false,"live":{"busy":false},"entries":[]}"#,
        ));
        assert!(c.live.queued().is_empty());
    }

    #[test]
    fn hello_says_whether_the_start_is_still_to_ask_for_and_a_reconnect_keeps_a_start_reached() {
        let hello = |session: u64, more: bool| {
            event(&format!(
                r#"{{"type":"hello","session":{session},"more":{more},"model":"m","live":{{"busy":false}},"entries":[{{"id":9,"kind":"user","text":"tail"}}]}}"#
            ))
        };
        let mut c = Conversation::default();
        c.apply(hello(1, true));
        assert_eq!(c.older, Older::Idle);
        c.apply(hello(1, false));
        assert_eq!(c.older, Older::Exhausted);
        c.apply(hello(1, true));
        assert_eq!(c.older, Older::Exhausted, "the same session on reconnect");
        c.apply(hello(2, true));
        assert_eq!(c.older, Older::Idle, "another session starts over");
    }

    #[test]
    fn an_older_page_goes_in_front_in_the_logs_order_and_a_stale_answer_is_dropped() {
        let mut c = Conversation::default();
        c.apply(event(r#"{"type":"hello","session":1,"more":true,"model":"m","live":{"busy":false},"entries":[{"id":10,"kind":"user","text":"b"}]}"#));
        let page = |ids: &str, more: bool| -> ClientHistory {
            serde_json::from_str(&format!(r#"{{"entries":[{ids}],"more":{more}}}"#)).unwrap()
        };
        let user = |id: u32| format!(r#"{{"id":{id},"kind":"user","text":"u"}}"#);

        let (before, attempt) = c.near_top(true, 0.0).unwrap();
        assert_eq!(before, 10);
        c.landed(
            Attempt::default(),
            Ok(page(&format!("{},{}", user(1), user(2)), false)),
            0.0,
        );
        assert_eq!(
            c.entries.len(),
            1,
            "an answer to another attempt changes nothing"
        );

        c.landed(
            attempt,
            Ok(page(&format!("{},{}", user(5), user(7)), true)),
            0.0,
        );
        assert_eq!(
            c.entries.iter().map(ClientEntry::id).collect::<Vec<_>>(),
            [5, 7, 10]
        );
        assert_eq!(c.older, Older::Idle);
        assert_eq!(c.turn_count(), 3);

        let (before, attempt) = c.near_top(false, 0.0).unwrap();
        assert_eq!(before, 5);
        c.landed(attempt, Err("down".into()), 3.0);
        assert_eq!(c.older, Older::Failed { at: 3.0 });
    }

    #[test]
    fn a_streamed_answer_with_no_entry_before_it_is_a_turn_of_its_own() {
        let mut c = Conversation::default();
        c.apply(event(r#"{"type":"hello","session":1,"more":false,"model":"m","live":{"busy":true},"entries":[]}"#));
        assert_eq!(c.turn_count(), 0);
        c.apply(event(r#"{"type":"live","session":1,"live":{"busy":true,"blocks":[{"type":"text","text":"hi"}]}}"#));
        assert_eq!(c.turn_count(), 1);
        assert_eq!(c.span(0), (Span::ORPHAN, true));
    }
}
