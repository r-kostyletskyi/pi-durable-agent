//! The transcript as the screen shows it, ported from `web/src/lib/turns.ts`: one turn per person's
//! message, and in each turn Pi's thinking and tool calls folded into activity groups between its
//! words. A group goes on across answers until words end it.
//!
//! A turn is built from its own slice of the entries (`spans` says where each lives), so a list that
//! windows its rows builds only the turns on screen.

use serde_json::Value;

use crate::protocol::{
    ClientAnswerStats, ClientAttachment, ClientBlock, ClientEntry, ClientLive, ClientNestedCall,
    NestedStatus, ToolStatus,
};

/// `Stopped`: the call has no result and never will, its answer was stopped or failed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StepStatus {
    Pending,
    Running,
    Done,
    Error,
    Stopped,
}

/// The result entry of a call, the parts the transcript shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ToolResult<'a> {
    /// The entry that holds it: where its pictures are fetched from.
    pub entry: u64,
    pub text: &'a str,
    /// An edit's diff as the tool wrote it.
    pub diff: Option<&'a str>,
    pub is_error: bool,
    pub truncated: bool,
    /// How many pictures the call returned.
    pub images: usize,
    pub at: Option<f64>,
    pub duration_ms: Option<f64>,
    /// The calls the tool made itself.
    pub calls: &'a [ClientNestedCall],
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolStep<'a> {
    pub key: String,
    pub id: &'a str,
    pub name: &'a str,
    pub args: Option<&'a Value>,
    pub status: StepStatus,
    pub result: Option<ToolResult<'a>>,
    /// The calls this one made itself (a script's), each a step: from its result, or live while it runs.
    pub calls: Vec<ToolStep<'a>>,
    /// Made by another call: its output and diff stayed with that call, so only its arguments, status and
    /// error are here, and `id` is the caller's.
    pub nested: bool,
}

/// The steps of the calls `caller` made itself: a result's text is the call's error, as the output is not kept.
fn nested<'a>(
    caller: &str,
    id: &'a str,
    entry: u64,
    calls: &'a [ClientNestedCall],
) -> Vec<ToolStep<'a>> {
    calls
        .iter()
        .enumerate()
        .map(|(at, call)| {
            let status = match call.status {
                NestedStatus::Running => StepStatus::Running,
                NestedStatus::Ok => StepStatus::Done,
                NestedStatus::Error => StepStatus::Error,
                NestedStatus::Cancelled => StepStatus::Stopped,
            };
            ToolStep {
                key: format!("{caller}/c{at}"),
                id,
                name: &call.name,
                args: Some(&call.args),
                status,
                result: matches!(status, StepStatus::Done | StepStatus::Error).then(|| {
                    ToolResult {
                        entry,
                        text: call.error.as_deref().unwrap_or(""),
                        diff: None,
                        is_error: status == StepStatus::Error,
                        truncated: false,
                        images: 0,
                        at: None,
                        duration_ms: call.duration_ms,
                        calls: &[],
                    }
                }),
                calls: Vec::new(),
                nested: true,
            }
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub enum Step<'a> {
    Thinking {
        key: String,
        text: &'a str,
        streaming: bool,
    },
    Tool(ToolStep<'a>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group<'a> {
    pub key: String,
    pub steps: Vec<Step<'a>>,
    pub live: bool,
    pub started_at: Option<f64>,
    pub ended_at: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Item<'a> {
    Activity(Group<'a>),
    Reply {
        key: String,
        text: &'a str,
        streaming: bool,
    },
    Error {
        key: String,
        text: &'a str,
    },
}

#[cfg(test)]
impl Item<'_> {
    pub fn key(&self) -> &str {
        match self {
            Self::Activity(group) => &group.key,
            Self::Reply { key, .. } | Self::Error { key, .. } => key,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TurnStats<'a> {
    pub model: &'a str,
    pub thinking_level: Option<&'a str>,
    pub responses: usize,
    /// The newest response's prompt: the context the turn has grown to.
    pub context: f64,
    /// How much of `context` the provider served from its cache.
    pub cached: f64,
    pub output: f64,
    pub cost: f64,
    pub started_at: Option<f64>,
    pub ended_at: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct User<'a> {
    pub text: &'a str,
    pub at: Option<f64>,
    pub files: &'a [ClientAttachment],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Turn<'a> {
    pub key: String,
    pub user: Option<User<'a>>,
    pub items: Vec<Item<'a>>,
    pub live: bool,
    pub stats: Option<TurnStats<'a>>,
    /// The boundary a compaction left: what the model was handed instead of everything above it.
    pub compacted: Option<Compacted<'a>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Compacted<'a> {
    pub summary: Option<&'a str>,
}

/// What a turn begins with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Start {
    User(u64),
    Compaction(u64),
    /// An answer with no message before it.
    Answer,
}

/// Where a turn lives: `entries[from..to]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    pub start: Start,
    pub from: usize,
    pub to: usize,
}

impl Span {
    /// The turn a streamed answer opens when no entry has begun one.
    pub const ORPHAN: Self = Self {
        start: Start::Answer,
        from: 0,
        to: 0,
    };

    pub fn key(&self) -> String {
        match self.start {
            Start::User(id) => format!("t{id}"),
            Start::Compaction(id) => format!("c{id}"),
            Start::Answer => "t0".to_owned(),
        }
    }
}

/// The turns of `entries`: a message or a compaction begins one, and an answer with none before it
/// begins one of its own. Tool results and other entries belong to the turn they fall in.
pub fn spans(entries: &[ClientEntry]) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    for (at, entry) in entries.iter().enumerate() {
        let start = match entry {
            ClientEntry::User { id, .. } => Start::User(*id),
            ClientEntry::Compaction { id, .. } => Start::Compaction(*id),
            ClientEntry::Assistant { .. } if spans.is_empty() => Start::Answer,
            _ => continue,
        };
        if let Some(last) = spans.last_mut() {
            last.to = at;
        }
        spans.push(Span {
            start,
            from: at,
            to: entries.len(),
        });
    }
    spans
}

/// The turn `span` holds. `newest`: the last turn, which the streamed answer and the run's mark belong to.
pub fn turn<'a>(
    entries: &'a [ClientEntry],
    span: Span,
    newest: bool,
    live: &'a ClientLive,
) -> Turn<'a> {
    let mut build = Build {
        entries,
        live,
        from: span.from,
        // The newest answer's calls can still run while the agent works; any older call without a result never will.
        last_answer: entries
            .iter()
            .rposition(|entry| matches!(entry, ClientEntry::Assistant { .. })),
        turn: Turn {
            key: span.key(),
            user: None,
            items: Vec::new(),
            live: false,
            stats: None,
            compacted: None,
        },
        group: None,
        groups: 0,
        replies: 0,
        measured: Vec::new(),
    };
    for (at, entry) in entries[span.from..span.to].iter().enumerate() {
        let at = span.from + at;
        match entry {
            ClientEntry::User {
                text, at, files, ..
            } => {
                build.turn.user = Some(User {
                    text,
                    at: *at,
                    files,
                });
            }
            ClientEntry::Assistant {
                blocks,
                error,
                stats,
                id,
            } => build.answer(
                Some(at),
                blocks,
                false,
                error.as_deref(),
                stats.as_ref(),
                *id,
            ),
            ClientEntry::Compaction { summary, .. } => {
                build.turn.compacted = Some(Compacted {
                    summary: summary.as_deref(),
                });
            }
            ClientEntry::ToolResult { .. } | ClientEntry::Other { .. } => {}
        }
    }
    if newest && let Some(blocks) = &live.blocks {
        build.answer(None, blocks, true, None, None, 0);
    }
    build.flush();
    let mut turn = build.turn;
    turn.live = newest && live.busy;
    turn.stats = stats_of(&turn, &build.measured);
    turn
}

/// Every turn of `entries`, as a screen that shows them all would build them.
#[cfg(test)]
pub fn turns_of<'a>(entries: &'a [ClientEntry], live: &'a ClientLive) -> Vec<Turn<'a>> {
    let mut spans = spans(entries);
    if spans.is_empty() && live.blocks.is_some() {
        spans.push(Span::ORPHAN);
    }
    let last = spans.len().saturating_sub(1);
    spans
        .iter()
        .enumerate()
        .map(|(at, span)| turn(entries, *span, at == last, live))
        .collect()
}

struct Build<'a> {
    entries: &'a [ClientEntry],
    live: &'a ClientLive,
    /// Where the turn starts: a call's result is never above it.
    from: usize,
    last_answer: Option<usize>,
    turn: Turn<'a>,
    group: Option<Group<'a>>,
    groups: usize,
    replies: usize,
    measured: Vec<&'a ClientAnswerStats>,
}

impl<'a> Build<'a> {
    /// Words end the group, and so does an answer's error: it goes into the turn.
    fn flush(&mut self) {
        if let Some(group) = self.group.take() {
            self.turn.items.push(Item::Activity(group));
        }
    }

    /// The key the next step of the open group takes; opens a group when words ended the last one.
    fn next_step_key(&mut self, started_at: Option<f64>) -> String {
        if self.group.is_none() {
            self.group = Some(Group {
                key: format!("{}:a{}", self.turn.key, self.groups),
                steps: Vec::new(),
                live: false,
                started_at,
                ended_at: None,
            });
            self.groups += 1;
        }
        self.group.as_ref().map_or_else(String::new, |group| {
            format!("{}:{}", group.key, group.steps.len())
        })
    }

    // The first result for a call id: ids are unique, and web's map would keep the last of a duplicate.
    fn result_of(&self, call: &str) -> Option<ToolResult<'a>> {
        self.entries[self.from..]
            .iter()
            .find_map(|entry| match entry {
                ClientEntry::ToolResult {
                    id,
                    call_id,
                    text,
                    diff,
                    is_error,
                    truncated,
                    images,
                    at,
                    duration_ms,
                    calls,
                    ..
                } if call_id == call => Some(ToolResult {
                    entry: *id,
                    text,
                    diff: diff.as_deref(),
                    is_error: *is_error,
                    truncated: *truncated,
                    images: images.len(),
                    at: *at,
                    duration_ms: *duration_ms,
                    calls,
                }),
                _ => None,
            })
    }

    fn status_of(&self, id: &str, result: Option<ToolResult<'a>>, can_run: bool) -> StepStatus {
        if let Some(result) = result {
            return if result.is_error {
                StepStatus::Error
            } else {
                StepStatus::Done
            };
        }
        match self.live.tools.iter().find(|tool| tool.call_id == id) {
            Some(tool) => match tool.status {
                ToolStatus::Pending => StepStatus::Pending,
                ToolStatus::Running => StepStatus::Running,
                ToolStatus::Done => StepStatus::Done,
            },
            None if can_run => StepStatus::Pending,
            None => StepStatus::Stopped,
        }
    }

    /// One answer's blocks: a committed entry (`entry`, its place in the log) or the one streaming now.
    fn answer(
        &mut self,
        entry: Option<usize>,
        blocks: &'a [ClientBlock],
        streaming: bool,
        error: Option<&'a str>,
        stats: Option<&'a ClientAnswerStats>,
        id: u64,
    ) {
        let can_run = streaming || (self.live.busy && entry.is_some() && entry == self.last_answer);
        let started_at = if streaming {
            self.live.started_at
        } else {
            stats.map(|stats| stats.started_at)
        };
        let ended_at = stats.map(|stats| stats.started_at + stats.duration_ms.unwrap_or(0.0));
        if let Some(stats) = stats {
            self.measured.push(stats);
        }
        for (at, block) in blocks.iter().enumerate() {
            let growing = streaming && at == blocks.len() - 1;
            if let ClientBlock::Text { text, .. } = block {
                self.flush();
                if !text.trim().is_empty() {
                    let key = format!("{}:r{}", self.turn.key, self.replies);
                    self.replies += 1;
                    self.turn.items.push(Item::Reply {
                        key,
                        text,
                        streaming: growing,
                    });
                }
                continue;
            }
            let key = self.next_step_key(started_at);
            let (step, result_at) = match block {
                ClientBlock::ToolCall { id, name, args } => {
                    let result = self.result_of(id);
                    // The result's calls once it is here; while it runs, the ones the live state holds.
                    let calls = result.map_or_else(
                        || {
                            self.live
                                .tools
                                .iter()
                                .find(|tool| tool.call_id == *id)
                                .map_or(&[][..], |tool| tool.calls.as_slice())
                        },
                        |result| result.calls,
                    );
                    let entry = result.map_or(0, |result| result.entry);
                    let step = Step::Tool(ToolStep {
                        calls: nested(&key, id, entry, calls),
                        key,
                        id,
                        name,
                        args: args.as_ref(),
                        status: self.status_of(id, result, can_run),
                        result,
                        nested: false,
                    });
                    (step, result.and_then(|result| result.at))
                }
                ClientBlock::Thinking { text, .. } | ClientBlock::Text { text, .. } => (
                    Step::Thinking {
                        key,
                        text,
                        streaming: growing,
                    },
                    None,
                ),
            };
            if let Some(group) = &mut self.group {
                group.steps.push(step);
                group.live |= can_run;
                reach(group, result_at);
                reach(group, ended_at);
            }
        }
        if let Some(error) = error {
            self.flush();
            self.turn.items.push(Item::Error {
                key: format!("{}:e{id}", self.turn.key),
                text: error,
            });
        }
    }
}

/// A group ends at the latest time any of its steps reports.
fn reach(group: &mut Group, at: Option<f64>) {
    if let Some(at) = at {
        group.ended_at = Some(group.ended_at.map_or(at, |ended| ended.max(at)));
    }
}

fn stats_of<'a>(turn: &Turn, measured: &[&'a ClientAnswerStats]) -> Option<TurnStats<'a>> {
    let (first, last) = (measured.first()?, measured.last()?);
    let ended_at = last.started_at + last.duration_ms.unwrap_or(0.0);
    Some(TurnStats {
        model: &last.model,
        thinking_level: last.thinking_level.as_deref(),
        responses: measured.len(),
        context: last.input,
        cached: last.cached,
        output: measured.iter().map(|stats| stats.output).sum(),
        cost: measured.iter().map(|stats| stats.cost).sum(),
        started_at: Some(
            turn.user
                .and_then(|user| user.at)
                .unwrap_or(first.started_at),
        ),
        ended_at: (!turn.live).then_some(ended_at),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(json: &str) -> Vec<ClientEntry> {
        serde_json::from_str(json).unwrap()
    }

    fn idle() -> ClientLive {
        ClientLive::default()
    }

    fn busy() -> ClientLive {
        ClientLive {
            busy: true,
            ..ClientLive::default()
        }
    }

    fn stats(started: u32, input: u32, cached: u32, cost: f64, reason: &str) -> String {
        format!(
            r#"{{"model":"m1","stopReason":"{reason}","input":{input},"cached":{cached},"output":10,"cost":{cost},"startedAt":{started},"durationMs":1000}}"#
        )
    }

    fn statuses(turn: &Turn) -> Vec<String> {
        let Item::Activity(group) = &turn.items[0] else {
            panic!("the turn starts with a group");
        };
        group
            .steps
            .iter()
            .map(|step| match step {
                Step::Thinking { .. } => "thinking".to_owned(),
                Step::Tool(tool) => format!("{:?}", tool.status),
            })
            .collect()
    }

    #[test]
    fn calls_across_answers_fold_into_one_group_until_words_end_it() {
        let log = entries(&format!(
            r#"[
            {{"id":1,"kind":"user","text":"hi","at":1000}},
            {{"id":2,"kind":"assistant","blocks":[{{"type":"thinking","text":"hmm"}},{{"type":"toolCall","id":"a","name":"read","args":{{"path":"x.ts"}}}}],
              "stats":{}}},
            {{"id":3,"kind":"toolResult","callId":"a","name":"read","text":"out","isError":false,"at":2500}},
            {{"id":4,"kind":"assistant","blocks":[{{"type":"toolCall","id":"b","name":"bash","args":{{"command":"ls"}}}},{{"type":"text","text":"Done."}}],
              "stats":{}}},
            {{"id":5,"kind":"toolResult","callId":"b","name":"read","text":"out","isError":true,"at":4500}}]"#,
            stats(1000, 100, 40, 0.01, "toolUse"),
            stats(3000, 300, 200, 0.02, "stop")
        ));
        let live = idle();
        let turns = turns_of(&log, &live);
        let turn = &turns[0];

        assert_eq!(turns.len(), 1);
        assert!(matches!(
            turn.items.as_slice(),
            [Item::Activity(_), Item::Reply { .. }]
        ));
        assert_eq!(statuses(turn), ["thinking", "Done", "Error"]);
        let Item::Activity(group) = &turn.items[0] else {
            unreachable!()
        };
        assert_eq!(group.ended_at, Some(4500.0));
        assert_eq!(
            crate::step_summary::summarize(&group.steps, false),
            "Thought, read 1 file and ran 1 command"
        );
        assert_eq!(
            turn.stats,
            Some(TurnStats {
                model: "m1",
                thinking_level: None,
                responses: 2,
                context: 300.0,
                cached: 200.0,
                output: 20.0,
                cost: 0.03,
                started_at: Some(1000.0),
                ended_at: Some(4000.0),
            })
        );
    }

    #[test]
    fn a_call_without_a_result_stopped_unless_the_run_can_still_reach_it() {
        let log = entries(
            r#"[{"id":1,"kind":"user","text":"hi"},
                {"id":2,"kind":"assistant","blocks":[{"type":"toolCall","id":"a","name":"edit","args":{"path":"y"}}]}]"#,
        );
        let running = ClientLive {
            tools: serde_json::from_str(r#"[{"callId":"a","name":"edit","status":"running"}]"#)
                .unwrap(),
            ..busy()
        };
        assert_eq!(statuses(&turns_of(&log, &idle())[0]), ["Stopped"]);
        assert_eq!(statuses(&turns_of(&log, &busy())[0]), ["Pending"]);
        assert_eq!(statuses(&turns_of(&log, &running)[0]), ["Running"]);
    }

    #[test]
    fn a_scripts_calls_are_its_steps_live_while_it_runs_then_as_its_result_kept_them() {
        let log = entries(
            r#"[{"id":1,"kind":"user","text":"hi"},
                {"id":2,"kind":"assistant","blocks":[{"type":"toolCall","id":"a","name":"codemode","args":{"code":"…"}}]}]"#,
        );
        let running = ClientLive {
            tools: serde_json::from_str(
                r#"[{"callId":"a","name":"codemode","status":"running","calls":[
                    {"name":"read","args":{"path":"a.ts"},"status":"ok","durationMs":3},
                    {"name":"bash","args":{"command":"pnpm test"},"status":"running"}]}]"#,
            )
            .unwrap(),
            ..busy()
        };
        let calls = |turns: &[Turn]| -> Vec<(String, StepStatus, bool)> {
            let Item::Activity(group) = &turns[0].items[0] else {
                panic!("a group")
            };
            let Step::Tool(tool) = &group.steps[0] else {
                panic!("a call")
            };
            tool.calls
                .iter()
                .map(|call| (call.key.clone(), call.status, call.nested))
                .collect()
        };
        assert_eq!(
            calls(&turns_of(&log, &running)),
            [
                ("t1:a0:0/c0".to_owned(), StepStatus::Done, true),
                ("t1:a0:0/c1".to_owned(), StepStatus::Running, true),
            ]
        );

        let mut done = log.clone();
        done.extend(entries(
            r#"[{"id":3,"kind":"toolResult","callId":"a","name":"codemode","text":"ok","isError":false,"calls":[
                {"name":"read","args":{"path":"a.ts"},"status":"ok"},
                {"name":"bash","args":{"command":"pnpm test"},"status":"error","error":"exit 1"},
                {"name":"edit","args":{},"status":"cancelled"}]}]"#,
        ));
        let still = idle();
        let turns = turns_of(&done, &still);
        assert_eq!(
            calls(&turns)
                .into_iter()
                .map(|(_, status, _)| status)
                .collect::<Vec<_>>(),
            [StepStatus::Done, StepStatus::Error, StepStatus::Stopped]
        );
        let Item::Activity(group) = &turns[0].items[0] else {
            panic!("a group")
        };
        let Step::Tool(tool) = &group.steps[0] else {
            panic!("a call")
        };
        assert_eq!(
            tool.calls[1].result.map(|result| result.text),
            Some("exit 1"),
            "a failed call's words are its error"
        );
    }

    #[test]
    fn an_older_answers_call_never_runs_even_while_the_agent_works() {
        let log = entries(
            r#"[{"id":1,"kind":"user","text":"hi"},
                {"id":2,"kind":"assistant","blocks":[{"type":"toolCall","id":"a","name":"edit"}]},
                {"id":3,"kind":"assistant","blocks":[{"type":"toolCall","id":"b","name":"edit"}]}]"#,
        );
        let live = busy();
        let turns = turns_of(&log, &live);
        let Item::Activity(group) = &turns[0].items[0] else {
            panic!("a group")
        };
        let status = |step: &Step| match step {
            Step::Tool(tool) => tool.status,
            Step::Thinking { .. } => unreachable!(),
        };
        assert_eq!(status(&group.steps[0]), StepStatus::Stopped);
        assert_eq!(status(&group.steps[1]), StepStatus::Pending);
    }

    #[test]
    fn a_groups_key_is_the_same_streaming_and_stored() {
        let user = r#"{"id":1,"kind":"user","text":"hi"}"#;
        let call = r#"{"type":"toolCall","id":"a","name":"read","args":{"path":"x"}}"#;
        let streaming_log = entries(&format!("[{user}]"));
        let streaming = ClientLive {
            blocks: Some(serde_json::from_str(&format!("[{call}]")).unwrap()),
            ..busy()
        };
        let stored_log = entries(&format!(
            r#"[{user},{{"id":2,"kind":"assistant","blocks":[{call}]}}]"#
        ));

        let live = busy();
        let before = turns_of(&streaming_log, &streaming);
        let after = turns_of(&stored_log, &live);
        assert_eq!(before[0].items[0].key(), after[0].items[0].key());
        assert!(before[0].live);
    }

    #[test]
    fn the_messages_on_both_sides_of_a_compaction_split_where_it_cut() {
        let log = entries(
            r###"[{"id":1,"kind":"user","text":"before"},
                {"id":2,"kind":"assistant","blocks":[{"type":"text","text":"an answer"}]},
                {"id":3,"kind":"compaction","summary":"## Goal\nship it"},
                {"id":4,"kind":"user","text":"after"}]"###,
        );
        let live = idle();
        let turns = turns_of(&log, &live);

        assert_eq!(
            turns
                .iter()
                .map(|turn| turn.user.map_or("compacted", |user| user.text))
                .collect::<Vec<_>>(),
            ["before", "compacted", "after"],
        );
        assert_eq!(
            turns[1].compacted,
            Some(Compacted {
                summary: Some("## Goal\nship it")
            })
        );
        assert!(turns[1].items.is_empty());
        assert_eq!(turns[2].compacted, None);
        let mut keys: Vec<_> = turns.iter().map(|turn| turn.key.clone()).collect();
        keys.dedup();
        assert_eq!(keys.len(), 3);
    }

    #[test]
    fn an_answer_with_no_message_before_it_opens_a_turn_and_an_error_ends_the_group() {
        let log = entries(
            r#"[{"id":5,"kind":"toolResult","callId":"z","name":"bash","text":"","isError":false},
                {"id":6,"kind":"assistant","blocks":[{"type":"thinking","text":"hmm"},{"type":"text","text":"  "}],"error":"429 rate limited"},
                {"id":7,"kind":"assistant","blocks":[{"type":"thinking","text":"again"}]}]"#,
        );
        let live = idle();
        let turns = turns_of(&log, &live);

        assert_eq!(turns.len(), 1);
        assert_eq!(turns[0].key, "t0");
        // An empty text block ends the group but is not drawn; the error is its own item.
        assert!(matches!(
            turns[0].items.as_slice(),
            [
                Item::Activity(_),
                Item::Error {
                    text: "429 rate limited",
                    ..
                },
                Item::Activity(_)
            ]
        ));
        assert_eq!(
            turns[0].items.iter().map(Item::key).collect::<Vec<_>>(),
            ["t0:a0", "t0:e6", "t0:a1"]
        );
    }
}
