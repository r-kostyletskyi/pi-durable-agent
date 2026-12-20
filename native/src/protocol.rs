//! The parts of `shared/protocol.ts` this client reads, mirrored by hand: keep the names in step.

use serde::Deserialize;

/// One row of the session list (`SessionSummary`); fields this client does not show are skipped.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummary {
    pub id: u64,
    pub archived: bool,
    pub title: Option<String>,
    pub busy: bool,
    pub active_at: Option<f64>,
    pub unseen: bool,
}

/// One frame of `GET /api/sessions/events` (`SessionsEvent`): the whole list on connect, then the
/// rows that changed and the ids that are gone.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SessionsEvent {
    Sessions {
        sessions: Vec<SessionSummary>,
    },
    Rows {
        rows: Vec<SessionSummary>,
        gone: Vec<u64>,
    },
    /// `extension-notice`, and any type a newer server adds: nothing for the list.
    #[serde(other)]
    Other,
}

/// The list after one frame, as `web/src/lib/session-list.ts` applies it: `sessions` replaces it,
/// `rows` upserts what it carries and drops what is gone. The result is in `shown`'s order.
pub fn with_sessions_event(
    mut rows: Vec<SessionSummary>,
    event: SessionsEvent,
) -> Vec<SessionSummary> {
    match event {
        SessionsEvent::Sessions { sessions } => rows = sessions,
        SessionsEvent::Rows {
            rows: changed,
            gone,
        } => {
            rows.retain(|row| {
                !gone.contains(&row.id) && !changed.iter().any(|new| new.id == row.id)
            });
            rows.extend(changed);
        }
        SessionsEvent::Other => {}
    }
    shown(rows)
}

/// One block of an answer (`ClientBlock`). In a `live` frame a text block may carry only its end,
/// from offset `from` of the block held at its position; a tool call without `args` keeps those held.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ClientBlock {
    Text {
        text: String,
        #[serde(default)]
        from: usize,
    },
    Thinking {
        text: String,
        #[serde(default)]
        from: usize,
    },
    ToolCall {
        id: String,
        name: String,
        #[serde(default)]
        args: Option<serde_json::Value>,
    },
}

/// One committed entry of the transcript (`ClientEntry`): immutable once sent, ordered by `id`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ClientEntry {
    User {
        id: u64,
        text: String,
    },
    Assistant {
        id: u64,
        blocks: Vec<ClientBlock>,
        #[serde(default)]
        error: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    ToolResult {
        id: u64,
        name: String,
        text: String,
        is_error: bool,
    },
    Compaction {
        id: u64,
    },
    Other {
        id: u64,
    },
}

impl ClientEntry {
    pub fn id(&self) -> u64 {
        match self {
            Self::User { id, .. }
            | Self::Assistant { id, .. }
            | Self::ToolResult { id, .. }
            | Self::Compaction { id }
            | Self::Other { id } => *id,
        }
    }
}

/// What is happening now (`ClientLive`), the parts this client shows.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct ClientLive {
    pub busy: bool,
    /// The answer being streamed, before it is committed as an entry.
    #[serde(default)]
    pub blocks: Option<Vec<ClientBlock>>,
}

/// One frame of `GET /api/events` (`ServerEvent`).
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ServerEvent {
    Hello {
        session: u64,
        entries: Vec<ClientEntry>,
        live: ClientLive,
    },
    Entries {
        entries: Vec<ClientEntry>,
    },
    Live {
        live: ClientLive,
    },
    /// `extension-notice`, and any type a newer server adds: nothing for the transcript.
    #[serde(other)]
    Other,
}

/// The rows the list shows, as `web/src/lib/session-order.ts` orders them: archived ones left out,
/// the newest run first, a session never worked in last.
pub fn shown(mut rows: Vec<SessionSummary>) -> Vec<SessionSummary> {
    rows.retain(|row| !row.archived);
    rows.sort_by(|left, right| {
        right
            .active_at
            .unwrap_or(0.0)
            .total_cmp(&left.active_at.unwrap_or(0.0))
    });
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(json: &str) -> SessionsEvent {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn the_list_reads_the_servers_rows_and_shows_the_newest_unarchived_first() {
        let rows = with_sessions_event(
            Vec::new(),
            frame(
                r#"{"type":"sessions","sessions":[
            {"id":1,"name":null,"title":"old","cwd":"/a","model":null,"thinkingLevel":"off","busy":false,"archived":false,"activeAt":100,"unseen":false},
            {"id":2,"name":null,"title":null,"cwd":null,"model":null,"thinkingLevel":null,"busy":false,"archived":false,"activeAt":null,"unseen":false},
            {"id":3,"name":"n","title":"new","cwd":"/a","model":null,"thinkingLevel":null,"busy":true,"archived":false,"activeAt":300,"unseen":true,"mark":"x","endedAt":250},
            {"id":4,"name":null,"title":"gone","cwd":"/a","model":null,"thinkingLevel":null,"busy":false,"archived":true,"activeAt":400,"unseen":false}
        ]}"#,
            ),
        );

        assert_eq!(rows.iter().map(|row| row.id).collect::<Vec<_>>(), [3, 1, 2]);
        assert!(rows[0].busy && rows[0].unseen);
        assert_eq!(rows[2].title, None);
    }

    #[test]
    fn a_rows_frame_updates_adds_archives_and_drops_rows() {
        let rows = with_sessions_event(
            Vec::new(),
            frame(
                r#"{"type":"sessions","sessions":[
            {"id":1,"title":"a","busy":false,"archived":false,"activeAt":100,"unseen":false},
            {"id":2,"title":"b","busy":false,"archived":false,"activeAt":200,"unseen":false},
            {"id":3,"title":"c","busy":false,"archived":false,"activeAt":300,"unseen":false}
        ]}"#,
            ),
        );
        let rows = with_sessions_event(
            rows,
            frame(
                r#"{"type":"rows","gone":[2],"rows":[
            {"id":1,"title":"a, renamed","busy":true,"archived":false,"activeAt":400,"unseen":false},
            {"id":3,"title":"c","busy":false,"archived":true,"activeAt":300,"unseen":false},
            {"id":5,"title":"new","busy":false,"archived":false,"activeAt":350,"unseen":false}
        ]}"#,
            ),
        );
        let rows = with_sessions_event(
            rows,
            frame(r#"{"type":"extension-notice","notice":{"level":"success","message":"m"}}"#),
        );

        assert_eq!(rows.iter().map(|row| row.id).collect::<Vec<_>>(), [1, 5]);
        assert_eq!(rows[0].title.as_deref(), Some("a, renamed"));
        assert!(rows[0].busy);
    }
}
