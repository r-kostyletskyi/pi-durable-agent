//! The parts of `shared/protocol.ts` this client reads, mirrored by hand: keep the names in step.

use serde::Deserialize;

/// One row of the session list (`SessionSummary`); fields this client does not show are skipped.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummary {
    pub id: u64,
    pub archived: bool,
    /// The name set by hand; `None` while the first question still names the session.
    #[serde(default)]
    pub name: Option<String>,
    pub title: Option<String>,
    pub busy: bool,
    pub active_at: Option<f64>,
    pub unseen: bool,
    /// The folder the session works in.
    #[serde(default)]
    pub cwd: Option<String>,
    /// `provider/id` of the model it answers with.
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub thinking_level: Option<String>,
    /// What an extension that holds the session says instead of the working pulse: drawn as a mark.
    #[serde(default)]
    pub mark: Option<String>,
    /// The folder this row's folder is shown under in the sidebar, as a worktree under its repository.
    #[serde(default)]
    pub under: Option<String>,
    /// The session this one was started from, when something other than a person started it.
    #[serde(default)]
    pub parent: Option<u64>,
}

/// How an extension's notice is told (`ExtensionNotice.level`): web's toast kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NoticeLevel {
    Success,
    Error,
}

/// Something an extension says outside any transcript (`ExtensionNotice`): a toast. With `session` it is that
/// session's own, `message` its title and `description` the line under it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ExtensionNotice {
    pub level: NoticeLevel,
    pub message: String,
    #[serde(default)]
    pub session: Option<u64>,
    #[serde(default)]
    pub description: Option<String>,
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
    #[serde(rename = "extension-notice")]
    ExtensionNotice {
        notice: ExtensionNotice,
    },
    /// Any type a newer server adds: nothing for the list.
    #[serde(other)]
    Other,
}

/// The list after one frame, as `web/src/lib/session-list.ts` applies it: `sessions` replaces it,
/// `rows` upserts what it carries and drops what is gone. The result is in `shown`'s order, archived rows kept.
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
        SessionsEvent::ExtensionNotice { .. } | SessionsEvent::Other => {}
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

/// What one model response cost and how long it took (`ClientAnswerStats`); the tokens are counts
/// and the times Unix milliseconds, all numbers as JavaScript has them.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientAnswerStats {
    pub model: String,
    #[serde(default)]
    pub thinking_level: Option<String>,
    /// Prompt tokens, cache reads and writes included: the context the response was sent with.
    pub input: f64,
    pub cached: f64,
    pub output: f64,
    pub cost: f64,
    pub started_at: f64,
    #[serde(default)]
    pub duration_ms: Option<f64>,
}

/// A file sent with a message (`ClientAttachment`): `path` is where the server keeps it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ClientAttachment {
    pub name: String,
    pub path: String,
    pub size: f64,
    pub image: bool,
}

/// What `POST /api/files` answers: where the server keeps the upload, and how big it is.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct UploadedFile {
    pub path: String,
    pub size: f64,
}

/// One committed entry of the transcript (`ClientEntry`): immutable once sent, ordered by `id`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ClientEntry {
    User {
        id: u64,
        text: String,
        #[serde(default)]
        at: Option<f64>,
        #[serde(default)]
        files: Vec<ClientAttachment>,
    },
    Assistant {
        id: u64,
        blocks: Vec<ClientBlock>,
        #[serde(default)]
        error: Option<String>,
        #[serde(default)]
        stats: Option<ClientAnswerStats>,
    },
    #[serde(rename_all = "camelCase")]
    ToolResult {
        id: u64,
        call_id: String,
        name: String,
        text: String,
        is_error: bool,
        /// The server cut the output, so its lines cannot be counted.
        #[serde(default)]
        truncated: bool,
        /// The pictures the call returned, in the order of `GET /api/entry-image`'s `index`: only how
        /// many is read, the bytes are fetched by entry and position.
        #[serde(default)]
        images: Vec<serde::de::IgnoredAny>,
        /// An edit's diff as the tool wrote it: `+12 text`, `-12 text`, ` 12 text`, and `   ...` where lines are skipped.
        #[serde(default)]
        diff: Option<String>,
        #[serde(default)]
        at: Option<f64>,
        #[serde(default)]
        duration_ms: Option<f64>,
        /// The calls the tool made itself, in order: a code mode script's.
        #[serde(default)]
        calls: Vec<ClientNestedCall>,
    },
    Compaction {
        id: u64,
        #[serde(default)]
        summary: Option<String>,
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
            | Self::Compaction { id, .. }
            | Self::Other { id } => *id,
        }
    }
}

/// Who wrote a message that is not the person's (`ClientAuthor`): an agent.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ClientAuthor {
    pub name: String,
}

/// When a waiting message is read: after the run's next step, or after its answer.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum QueuedMode {
    Steer,
    FollowUp,
}

/// A message waiting in `pi.inbox` until the run reaches the boundary its mode names (`ClientQueued`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ClientQueued {
    pub id: u64,
    pub mode: QueuedMode,
    /// What was typed, not the expansion the agent reads.
    pub text: String,
    #[serde(default)]
    pub files: Vec<ClientAttachment>,
    #[serde(default)]
    pub author: Option<ClientAuthor>,
}

/// A bar between a status field's label and its text: `fill` is 0 to 1, `tone` `warn` or `danger`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct StatusMeter {
    pub fill: f64,
    #[serde(default)]
    pub tone: Option<String>,
}

/// One field an extension adds to a status place (`ClientStatus`): drawn without knowing who sent it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ClientStatus {
    /// The folder name of the extension that wrote it: a key, never a name the code branches on.
    pub source: String,
    /// `start`, `center`, `end`, `composer` or `title`.
    pub slot: String,
    pub text: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub meter: Option<StatusMeter>,
    #[serde(default)]
    pub title: Option<String>,
}

/// One skill a session can run with `/skill:<name>` (`GET /api/skills`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SkillInfo {
    pub name: String,
    pub description: String,
}

/// One folder of `extensions/` as the owner sees it (`GET /api/extensions`, `ExtensionInfo`): `toggle` asks for a
/// switch in Settings, `error` is why its last load failed.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ExtensionInfo {
    pub name: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub toggle: bool,
    pub enabled: bool,
    #[serde(default)]
    pub installed: bool,
    pub error: Option<String>,
}

/// One model the picker offers (`ModelChoice`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelChoice {
    pub provider: String,
    pub id: String,
    pub name: String,
    pub context_window: f64,
    #[serde(default)]
    pub levels: Vec<String>,
}

impl ModelChoice {
    /// `provider/id`: how a session names its model, and what the picker keys its rows by.
    pub fn key(&self) -> String {
        format!("{}/{}", self.provider, self.id)
    }
}

/// The model and thinking level a new session starts with (`DefaultModel`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DefaultModel {
    pub provider: String,
    pub model_id: String,
    pub thinking_level: String,
}

/// What `GET /api/models` answers: the scoped models, the whole catalogue and the default.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Models {
    pub scoped: Vec<ModelChoice>,
    pub all: Vec<ModelChoice>,
    #[serde(default)]
    pub default: Option<DefaultModel>,
}

/// What a slash command did (`CommandResult`): `empty` means there was nothing for it to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CommandStatus {
    Started,
    Empty,
}

/// A call the run is making now (`ClientTool`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientTool {
    pub call_id: String,
    pub status: ToolStatus,
    /// The calls it has made so far, while it runs.
    #[serde(default)]
    pub calls: Vec<ClientNestedCall>,
}

/// A call one tool made of another (a code mode script's `tools.read()`), as a step of its own
/// (`ClientNestedCall`). `args` holds plain values only, strings cut to 200 characters.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientNestedCall {
    pub name: String,
    #[serde(default)]
    pub args: serde_json::Value,
    pub status: NestedStatus,
    #[serde(default)]
    pub duration_ms: Option<f64>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NestedStatus {
    Running,
    Ok,
    Error,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ToolStatus {
    Pending,
    Running,
    Done,
}

/// What is happening now (`ClientLive`), the parts this client shows.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientLive {
    pub busy: bool,
    /// The answer being streamed, before it is committed as an entry.
    #[serde(default)]
    pub blocks: Option<Vec<ClientBlock>>,
    /// Unix milliseconds when the streamed answer's request started.
    #[serde(default)]
    pub started_at: Option<f64>,
    #[serde(default)]
    pub tools: Vec<ClientTool>,
    /// A compaction is running now.
    #[serde(default)]
    pub compacting: bool,
    /// That compaction's last attempt failed and it waits before trying again.
    #[serde(default)]
    pub compaction_retrying: bool,
    /// The model's last attempt failed; the next one is due at `at`, Unix milliseconds.
    #[serde(default)]
    pub retry: Option<Retry>,
    /// The newest failure since a compaction last succeeded.
    #[serde(default)]
    pub compaction_failed: Option<CompactionFailed>,
    /// The messages waiting for the run. In a `live` frame absent means unchanged and `[]` means none now;
    /// `Conversation` resolves that, so what it holds is `Some` once a frame has come.
    #[serde(default)]
    pub queued: Option<Vec<ClientQueued>>,
    /// The fields extensions add to the status places, resolved the same way.
    #[serde(default)]
    pub status: Option<Vec<ClientStatus>>,
    /// Moves when an extension says the session changed in a way its entries do not show; kept until a frame
    /// moves it.
    #[serde(default)]
    pub revision: Option<u64>,
}

impl ClientLive {
    pub fn queued(&self) -> &[ClientQueued] {
        self.queued.as_deref().unwrap_or_default()
    }

    pub fn status(&self) -> &[ClientStatus] {
        self.status.as_deref().unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Retry {
    pub at: f64,
    pub error: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CompactionFailed {
    pub error: String,
}

/// Older entries, as `GET /api/history` answers them (`ClientHistory`): oldest of the page first.
#[derive(Debug, Deserialize)]
pub struct ClientHistory {
    pub entries: Vec<ClientEntry>,
    /// Older entries exist: ask again with this page's first id as `before`.
    pub more: bool,
}

/// One frame of `GET /api/events` (`ServerEvent`).
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ServerEvent {
    Hello {
        session: u64,
        entries: Vec<ClientEntry>,
        live: ClientLive,
        /// The log holds entries older than these.
        more: bool,
    },
    Entries {
        entries: Vec<ClientEntry>,
    },
    Live {
        live: ClientLive,
    },
    #[serde(rename = "extension-notice")]
    ExtensionNotice {
        notice: ExtensionNotice,
    },
    /// Any type a newer server adds: nothing for the transcript.
    #[serde(other)]
    Other,
}

/// The rows in the order `web/src/lib/session-order.ts` gives every list: the newest run first, a session never
/// worked in last. Archived rows stay: the archive is a view of them, and each list leaves them out itself.
pub fn shown(mut rows: Vec<SessionSummary>) -> Vec<SessionSummary> {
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
    fn the_list_reads_the_servers_rows_newest_first_and_keeps_the_archived_ones() {
        let rows = with_sessions_event(
            Vec::new(),
            frame(
                r#"{"type":"sessions","sessions":[
            {"id":1,"name":null,"title":"old","cwd":"/a","model":null,"thinkingLevel":"off","busy":false,"archived":false,"activeAt":100,"unseen":false},
            {"id":2,"name":null,"title":null,"cwd":null,"model":null,"thinkingLevel":null,"busy":false,"archived":false,"activeAt":null,"unseen":false},
            {"id":3,"name":"n","title":"new","cwd":"/a","model":null,"thinkingLevel":null,"busy":true,"archived":false,"activeAt":300,"unseen":true,"mark":"x","under":"/b","parent":2,"endedAt":250},
            {"id":4,"name":null,"title":"gone","cwd":"/a","model":null,"thinkingLevel":null,"busy":false,"archived":true,"activeAt":400,"unseen":false}
        ]}"#,
            ),
        );

        assert_eq!(
            rows.iter().map(|row| row.id).collect::<Vec<_>>(),
            [4, 3, 1, 2]
        );
        assert!(rows[1].busy && rows[1].unseen);
        assert_eq!(rows[1].mark.as_deref(), Some("x"));
        assert_eq!(rows[1].name.as_deref(), Some("n"));
        assert_eq!(rows[3].title, None);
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

        assert_eq!(rows.iter().map(|row| row.id).collect::<Vec<_>>(), [1, 5, 3]);
        assert!(rows[2].archived);
        assert_eq!(rows[0].title.as_deref(), Some("a, renamed"));
        assert!(rows[0].busy);
    }

    #[test]
    fn an_extension_notice_is_read_from_either_stream_with_or_without_its_session() {
        let own: ServerEvent = serde_json::from_str(
            r#"{"type":"extension-notice","session":4,"notice":{"level":"error","message":"m"}}"#,
        )
        .unwrap();
        let ServerEvent::ExtensionNotice { notice } = own else {
            panic!("{own:?}")
        };
        assert_eq!(
            notice,
            ExtensionNotice {
                level: NoticeLevel::Error,
                message: "m".into(),
                session: None,
                description: None
            }
        );

        let about: SessionsEvent = serde_json::from_str(
            r#"{"type":"extension-notice","notice":{"level":"success","message":"Done","session":7,"description":"d"}}"#,
        )
        .unwrap();
        let SessionsEvent::ExtensionNotice { notice } = about else {
            panic!("{about:?}")
        };
        assert_eq!(
            (notice.level, notice.session, notice.description.as_deref()),
            (NoticeLevel::Success, Some(7), Some("d"))
        );
    }
}
