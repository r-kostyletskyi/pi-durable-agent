//! The server's HTTP API, as this client calls it. Every call blocks: run it off the UI thread.

use std::io::BufReader;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::de::DeserializeOwned;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::failure::{REFUSED, UNREADABLE, plain, plain_io};
use crate::folders::FolderLayout;
use crate::prefs::Prefs;
use crate::protocol::{
    ClientHistory, ClientQueued, CommandStatus, ExtensionInfo, Models, SessionSummary, SkillInfo,
    UploadedFile,
};
use crate::sse;

/// The two servers this client can talk to, and the one in use. The same server, as the
/// browser reaches it from two places: on this machine, and over the LAN or a tailnet.
#[derive(Clone)]
pub struct Servers {
    local: String,
    remote: Option<String>,
    chosen: Arc<Mutex<Option<String>>>,
}

impl Servers {
    pub fn new(local: &str, remote: Option<&str>) -> Self {
        Self {
            local: local.trim_end_matches('/').to_owned(),
            remote: remote
                .map(|url| url.trim_end_matches('/'))
                .filter(|url| !url.is_empty())
                .map(str::to_owned),
            chosen: Arc::default(),
        }
    }

    /// Each address is `PI_DURABLE_LOCAL_URL` / `PI_DURABLE_REMOTE_URL` when the app starts, else the
    /// prefs file's, so a stale file never beats a deliberate override; else the one it was built with (an iPhone app has no environment, so
    /// `build.sh iphone` builds them in), else this Mac's server and no remote.
    pub fn from_prefs(prefs: &Prefs) -> Self {
        let setting = |pref: Option<String>, name: &str, built: Option<&str>| {
            std::env::var(name)
                .ok()
                .or(pref)
                .or_else(|| built.map(str::to_owned))
        };
        let local = setting(
            prefs.local_url(),
            "PI_DURABLE_LOCAL_URL",
            option_env!("PI_DURABLE_LOCAL_URL"),
        );
        let remote = setting(
            prefs.remote_url(),
            "PI_DURABLE_REMOTE_URL",
            option_env!("PI_DURABLE_REMOTE_URL"),
        );
        Self::new(
            local.as_deref().unwrap_or("http://127.0.0.1:8788"),
            remote.as_deref(),
        )
    }

    pub fn local(&self) -> &str {
        &self.local
    }

    pub fn remote(&self) -> Option<&str> {
        self.remote.as_deref()
    }

    /// The server in use, probing for it the first time. Blocks: run it off the UI thread.
    pub fn current(&self) -> String {
        self.chosen().unwrap_or_else(|| self.reprobe())
    }

    /// Takes `url` as the server in use without asking it: for a scene, which has no server to ask.
    pub fn choose(&self, url: &str) {
        *self.lock() = Some(url.to_owned());
    }

    /// The server in use, if one has been picked; never probes.
    pub fn chosen(&self) -> Option<String> {
        self.lock().clone()
    }

    /// Picks again, after a connection failed. When neither answers, the last pick stays.
    pub fn reprobe(&self) -> String {
        let picked = pick(&self.local, self.remote.as_deref());
        let mut chosen = self.lock();
        if picked.is_some() {
            *chosen = picked;
        }
        chosen.clone().unwrap_or_else(|| self.local.clone())
    }

    fn lock(&self) -> MutexGuard<'_, Option<String>> {
        self.chosen.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The first of `local` then `remote` whose `/api/health` answers, so the local one wins when both do.
pub fn pick(local: &str, remote: Option<&str>) -> Option<String> {
    [Some(local), remote]
        .into_iter()
        .flatten()
        .find(|url| answers(url))
        .map(str::to_owned)
}

/// Whether the server at `url` answers `/api/health`, within the probe's 2 s.
pub fn answers(url: &str) -> bool {
    PROBE.get(format!("{url}/api/health")).call().is_ok()
}

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| agent(Some(Duration::from_secs(15))));
// A file goes up in one request, which the server answers once it has read it all.
static UPLOADS: LazyLock<ureq::Agent> = LazyLock::new(|| agent(Some(Duration::from_secs(600))));
// A server that does not answer in this long is not the one to use.
static PROBE: LazyLock<ureq::Agent> = LazyLock::new(|| agent(Some(Duration::from_secs(2))));
// `/compact` answers when the compaction ends, which takes as long as it takes (`waitForTask` in
// `server/commands.ts`): no deadline but the one for connecting.
static COMMANDS: LazyLock<ureq::Agent> = LazyLock::new(|| build(None, None, None));
// An event stream stays open for as long as it is watched, so it has no deadline as a whole; but the server sends
// something (a frame, or its 45 s heartbeat) at least that often, so a read that waits longer than `READ_TIMEOUT`
// is a server that went without closing the socket (a Mac that slept, a network that changed).
static STREAMS: LazyLock<ureq::Agent> =
    LazyLock::new(|| build(None, Some(Duration::from_secs(15)), Some(READ_TIMEOUT)));
const READ_TIMEOUT: Duration = if cfg!(test) {
    Duration::from_millis(300)
} else {
    Duration::from_secs(60)
};

fn agent(global: Option<Duration>) -> ureq::Agent {
    build(global, Some(Duration::from_secs(15)), None)
}

fn build(
    global: Option<Duration>,
    recv_response: Option<Duration>,
    per_read: Option<Duration>,
) -> ureq::Agent {
    // The OS's own TLS and trust store, so a certificate the device trusts (mkcert's on the LAN) is trusted here.
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(global)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(recv_response)
        .timeout_per_read(per_read)
        .build()
        .into()
}

/// Sends a message to a session, with the uploaded files at `files`; `mode` is how it joins a run
/// already going (`SendMode`). Answers the queued messages an interrupt took back.
pub fn send(
    server: &str,
    session: u64,
    text: &str,
    files: &[String],
    mode: Option<&str>,
) -> Result<Vec<ClientQueued>, String> {
    let mut body = serde_json::json!({ "session": session, "text": text, "files": files });
    if let Some(mode) = mode {
        body["mode"] = mode.into();
    }
    // Web's words for a refusal of the message (`conversation.ts`), where `post` has the general ones.
    taken_back(server, "/api/messages", &body).map_err(|error| {
        if error.starts_with(REFUSED) {
            "the server refused the message".to_owned()
        } else {
            error
        }
    })
}

/// The page of entries older than `before` (`GET /api/history`), oldest first.
pub fn history(server: &str, session: u64, before: u64) -> Result<ClientHistory, String> {
    let mut response = AGENT
        .get(format!(
            "{server}/api/history?session={session}&before={before}"
        ))
        .call()
        .map_err(plain)?;
    // A page carries whole entries, tool output included: more than ureq's default 10 MB is not a page.
    let body = response
        .body_mut()
        .with_config()
        .limit(64 << 20)
        .read_to_string()
        .map_err(plain)?;
    serde_json::from_str(&body).map_err(|_| UNREADABLE.to_owned())
}

/// The body of a GET, as bytes: a picture. A body over `max` bytes is an error, not a truncated picture.
pub fn bytes(server: &str, path: &str, max: usize) -> Result<Vec<u8>, String> {
    let mut response = AGENT.get(format!("{server}{path}")).call().map_err(plain)?;
    response
        .body_mut()
        .with_config()
        .limit(max as u64)
        .read_to_vec()
        .map_err(plain)
}

/// `text` as a URL query value: everything but unreserved characters as `%XX`.
pub fn query_value(text: &str) -> String {
    escape(text, b"-_.~")
}

/// `text` as JavaScript's `encodeURIComponent` writes it, which leaves `! ' ( ) *` alone as well: what the
/// server's `decodeURIComponent` of `x-filename` reads back.
pub fn uri_component(text: &str) -> String {
    escape(text, b"-_.~!'()*")
}

fn escape(text: &str, kept: &[u8]) -> String {
    text.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || kept.contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

/// Uploads a file as the raw body, as web's `uploadFile` does: the name travels in `x-filename`, URI-encoded,
/// because a body has no room for it.
pub fn upload(
    server: &str,
    name: &str,
    body: impl ureq::AsSendBody,
) -> Result<UploadedFile, String> {
    let mut response = UPLOADS
        .post(format!("{server}/api/files"))
        .header("x-filename", uri_component(name))
        .send(body)
        .map_err(plain)?;
    json_of(&mut response)
}

/// Reads a JSON answer, which is small, so ureq's default limit is plenty.
fn json_of<T: DeserializeOwned>(
    response: &mut ureq::http::Response<ureq::Body>,
) -> Result<T, String> {
    let body = response.body_mut().read_to_string().map_err(plain)?;
    serde_json::from_str(&body).map_err(|_| UNREADABLE.to_owned())
}

/// Takes a waiting message out of `pi.inbox`; the server says where it got to: `aborted`, `already_placed`,
/// `settled` or `not_found`.
pub fn withdraw(server: &str, session: u64, id: u64) -> Result<String, String> {
    #[derive(serde::Deserialize)]
    struct Answer {
        result: String,
    }
    let mut response = AGENT
        .post(format!("{server}/api/queued/withdraw"))
        .header("content-type", "application/json")
        .send(serde_json::json!({ "session": session, "id": id }).to_string())
        .map_err(plain)?;
    Ok(json_of::<Answer>(&mut response)?.result)
}

/// Stops the session's run; answers the messages the person had queued, which the stop took back.
pub fn abort(server: &str, session: u64) -> Result<Vec<ClientQueued>, String> {
    taken_back(
        server,
        "/api/abort",
        &serde_json::json!({ "session": session }),
    )
}

/// A post whose answer is `{ withdrawn }`: the queued messages a stop or an interrupt took back.
fn taken_back(
    server: &str,
    path: &str,
    body: &serde_json::Value,
) -> Result<Vec<ClientQueued>, String> {
    #[derive(serde::Deserialize)]
    struct Answer {
        #[serde(default)]
        withdrawn: Vec<ClientQueued>,
    }
    let mut response = AGENT
        .post(format!("{server}{path}"))
        .header("content-type", "application/json")
        .send(body.to_string())
        .map_err(plain)?;
    Ok(json_of::<Answer>(&mut response)?.withdrawn)
}

/// The skills a session can run with `/skill:name` (`GET /api/skills`).
pub fn skills(server: &str, session: u64) -> Result<Vec<SkillInfo>, String> {
    #[derive(serde::Deserialize)]
    struct Answer {
        skills: Vec<SkillInfo>,
    }
    let mut response = AGENT
        .get(format!("{server}/api/skills?session={session}"))
        .call()
        .map_err(plain)?;
    Ok(json_of::<Answer>(&mut response)?.skills)
}

/// The files of the session's folder, as paths relative to it (`GET /api/project-files`).
pub fn project_files(server: &str, session: u64) -> Result<Vec<String>, String> {
    #[derive(serde::Deserialize)]
    struct Answer {
        files: Vec<String>,
    }
    let mut response = AGENT
        .get(format!("{server}/api/project-files?session={session}"))
        .call()
        .map_err(plain)?;
    // A big project's list is more than the default 10 MB limit of a body read as a string would allow for.
    let body = response
        .body_mut()
        .with_config()
        .limit(64 << 20)
        .read_to_string()
        .map_err(plain)?;
    serde_json::from_str::<Answer>(&body)
        .map(|answer| answer.files)
        .map_err(|_| UNREADABLE.to_owned())
}

/// What `POST /api/commands` takes.
pub fn command_body(session: u64, name: &str, args: &str) -> serde_json::Value {
    serde_json::json!({ "session": session, "name": name, "args": args })
}

/// Runs a slash command. `Empty` says it had nothing to do; a refusal is the server's own message
/// (`{"error"}` of a 400), as web's `runCommand` throws it.
pub fn run_command(
    server: &str,
    session: u64,
    name: &str,
    args: &str,
) -> Result<CommandStatus, String> {
    let mut response = COMMANDS
        .post(format!("{server}/api/commands"))
        .config()
        .http_status_as_error(false)
        .build()
        .header("content-type", "application/json")
        .send(command_body(session, name, args).to_string())
        .map_err(plain)?;
    let status = response.status();
    if status.is_success() {
        #[derive(serde::Deserialize)]
        struct Answer {
            status: CommandStatus,
        }
        return Ok(json_of::<Answer>(&mut response)?.status);
    }
    #[derive(serde::Deserialize)]
    struct Refusal {
        error: Option<String>,
    }
    Err(json_of::<Refusal>(&mut response)
        .ok()
        .and_then(|refusal| refusal.error)
        .unwrap_or_else(|| format!("/api/commands: {}", status.as_u16())))
}

/// Starts a session in `cwd`, or in the server's own folder when there is none to name.
pub fn create_session(server: &str, cwd: Option<&str>) -> Result<u64, String> {
    #[derive(serde::Deserialize)]
    struct Answer {
        session: u64,
    }
    let body = cwd.map_or_else(
        || serde_json::json!({}),
        |cwd| serde_json::json!({ "cwd": cwd }),
    );
    let mut response = AGENT
        .post(format!("{server}/api/sessions"))
        .header("content-type", "application/json")
        .send(body.to_string())
        .map_err(plain)?;
    Ok(json_of::<Answer>(&mut response)?.session)
}

/// Every session's row (`GET /api/sessions`): what web's `reload` asks for after a change the stream may not carry.
pub fn sessions(server: &str) -> Result<Vec<SessionSummary>, String> {
    #[derive(serde::Deserialize)]
    struct Answer {
        sessions: Vec<SessionSummary>,
    }
    let mut response = AGENT
        .get(format!("{server}/api/sessions"))
        .call()
        .map_err(plain)?;
    let body = response
        .body_mut()
        .with_config()
        .limit(64 << 20)
        .read_to_string()
        .map_err(plain)?;
    serde_json::from_str::<Answer>(&body)
        .map(|answer| answer.sessions)
        .map_err(|_| UNREADABLE.to_owned())
}

/// Archives a session, or brings it back (`POST /api/sessions/archive`).
pub fn set_archived(server: &str, session: u64, archived: bool) -> Result<(), String> {
    post(
        server,
        "/api/sessions/archive",
        &serde_json::json!({ "session": session, "archived": archived }),
    )
}

/// Names a session by hand; an empty `title` returns it to its automatic name (`POST /api/sessions/title`).
pub fn set_title(server: &str, session: u64, title: &str) -> Result<(), String> {
    post(
        server,
        "/api/sessions/title",
        &serde_json::json!({ "session": session, "title": title }),
    )
}

/// Takes a session out of the list for good (`POST /api/sessions/delete`).
pub fn delete_session(server: &str, session: u64) -> Result<(), String> {
    post(
        server,
        "/api/sessions/delete",
        &serde_json::json!({ "session": session }),
    )
}

/// Tells the server the person has seen what the session finished (`POST /api/sessions/seen`).
pub fn mark_seen(server: &str, session: u64) -> Result<(), String> {
    post(
        server,
        "/api/sessions/seen",
        &serde_json::json!({ "session": session }),
    )
}

/// The sidebar's folder order, sections, folds, names and colours (`GET /api/folder-layout`).
pub fn folder_layout(server: &str) -> Result<FolderLayout, String> {
    let mut response = AGENT
        .get(format!("{server}/api/folder-layout"))
        .call()
        .map_err(plain)?;
    json_of(&mut response)
}

pub fn save_folder_layout(server: &str, layout: &FolderLayout) -> Result<(), String> {
    put(server, "/api/folder-layout", &serde_json::json!(layout))
}

/// The folders the picker stars (`GET /api/favourites`).
pub fn favourites(server: &str) -> Result<Vec<String>, String> {
    #[derive(serde::Deserialize)]
    struct Answer {
        folders: Vec<String>,
    }
    let mut response = AGENT
        .get(format!("{server}/api/favourites"))
        .call()
        .map_err(plain)?;
    Ok(json_of::<Answer>(&mut response)?.folders)
}

pub fn save_favourites(server: &str, folders: &[String]) -> Result<(), String> {
    put(
        server,
        "/api/favourites",
        &serde_json::json!({ "folders": folders }),
    )
}

/// One folder of the server's disk and the folders in it (`GET /api/fs`): what the picker browses.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct FolderPage {
    pub path: String,
    pub parent: Option<String>,
    pub home: String,
    pub dirs: Vec<Dir>,
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct Dir {
    pub name: String,
    pub path: String,
}

/// `path` of `None` is the server's home folder; `hidden` lists the folders that start with a dot.
pub fn list_folders(server: &str, path: Option<&str>, hidden: bool) -> Result<FolderPage, String> {
    let wanted = path.map_or_else(String::new, |path| format!("path={}&", query_value(path)));
    let mut response = AGENT
        .get(format!(
            "{server}/api/fs?{wanted}hidden={}",
            if hidden { 1 } else { 0 }
        ))
        .call()
        .map_err(plain)?;
    json_of(&mut response)
}

/// Where the server runs (`GET /api/health`): its working folder and its home, where a first session starts.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct Health {
    pub cwd: String,
    pub home: String,
}

pub fn health(server: &str) -> Result<Health, String> {
    let mut response = AGENT
        .get(format!("{server}/api/health"))
        .call()
        .map_err(plain)?;
    json_of(&mut response)
}

/// The models the picker offers and the default (`GET /api/models`).
pub fn models(server: &str) -> Result<Models, String> {
    let mut response = AGENT
        .get(format!("{server}/api/models"))
        .call()
        .map_err(plain)?;
    let body = response
        .body_mut()
        .with_config()
        .limit(16 << 20)
        .read_to_string()
        .map_err(plain)?;
    serde_json::from_str(&body).map_err(|_| UNREADABLE.to_owned())
}

/// `POST /api/scoped` and `DELETE /api/scoped` take a model by its provider and id.
pub fn scoped_body(provider: &str, id: &str) -> serde_json::Value {
    serde_json::json!({ "provider": provider, "modelId": id })
}

/// Adds a model to the scoped list, or takes it out.
pub fn set_scoped(server: &str, provider: &str, id: &str, add: bool) -> Result<(), String> {
    let url = format!("{server}/api/scoped");
    let body = scoped_body(provider, id).to_string();
    let response = if add {
        AGENT
            .post(url)
            .header("content-type", "application/json")
            .send(body)
    } else {
        AGENT
            .delete(url)
            .force_send_body()
            .header("content-type", "application/json")
            .send(body)
    };
    response.map(drop).map_err(plain)
}

/// What `POST /api/default` takes: the model and thinking level a new session starts with.
pub fn default_body(provider: &str, id: &str, level: &str) -> serde_json::Value {
    serde_json::json!({ "model": { "provider": provider, "modelId": id }, "thinkingLevel": level })
}

pub fn set_default(server: &str, provider: &str, id: &str, level: &str) -> Result<(), String> {
    post(server, "/api/default", &default_body(provider, id, level))
}

/// What `POST /api/agent` takes: the session's model and thinking level, both set together as the picker does.
pub fn agent_body(session: u64, provider: &str, id: &str, level: &str) -> serde_json::Value {
    serde_json::json!({
        "session": session,
        "model": { "provider": provider, "modelId": id },
        "thinkingLevel": level,
    })
}

pub fn set_agent(
    server: &str,
    session: u64,
    provider: &str,
    id: &str,
    level: &str,
) -> Result<(), String> {
    post(
        server,
        "/api/agent",
        &agent_body(session, provider, id, level),
    )
}

/// Every folder of `extensions/` and whether it is on (`GET /api/extensions`).
pub fn extensions(server: &str) -> Result<Vec<ExtensionInfo>, String> {
    #[derive(serde::Deserialize)]
    struct Answer {
        extensions: Vec<ExtensionInfo>,
    }
    let mut response = AGENT
        .get(format!("{server}/api/extensions"))
        .call()
        .map_err(plain)?;
    Ok(json_of::<Answer>(&mut response)?.extensions)
}

/// Turns a folder on or off (`PUT /api/extensions/:name`); a refusal is the server's own message, as web's
/// `setExtensionEnabled` throws it.
pub fn set_extension_enabled(
    server: &str,
    name: &str,
    enabled: bool,
) -> Result<ExtensionInfo, String> {
    let mut response = AGENT
        .put(format!("{server}/api/extensions/{}", uri_component(name)))
        .config()
        .http_status_as_error(false)
        .build()
        .header("content-type", "application/json")
        .send(serde_json::json!({ "enabled": enabled }).to_string())
        .map_err(plain)?;
    let status = response.status();
    if status.is_success() {
        return json_of(&mut response);
    }
    #[derive(serde::Deserialize)]
    struct Refusal {
        error: Option<String>,
    }
    Err(json_of::<Refusal>(&mut response)
        .ok()
        .and_then(|refusal| refusal.error)
        .unwrap_or_else(|| status.as_u16().to_string()))
}

/// Calls an extension's server action (web's `callAction`): its `result`, or the server's `error` when it refuses.
pub fn action(
    server: &str,
    extension: &str,
    name: &str,
    session: Option<u64>,
    args: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    // Web's `JSON.stringify` leaves out `args: undefined`; an action may refuse a `null` it did not ask for.
    let mut body = serde_json::json!({});
    if !args.is_null() {
        body["args"] = args.clone();
    }
    if let Some(session) = session {
        body["session"] = session.into();
    }
    let path = format!(
        "/api/extensions/{}/actions/{}",
        uri_component(extension),
        uri_component(name)
    );
    let mut response = AGENT
        .post(format!("{server}{path}"))
        .config()
        .http_status_as_error(false)
        .build()
        .header("content-type", "application/json")
        .send(body.to_string())
        .map_err(plain)?;
    let status = response.status();
    let answer = json_of::<serde_json::Value>(&mut response);
    if status.is_success() {
        return answer.map(|answer| answer.get("result").cloned().unwrap_or_default());
    }
    Err(answer
        .ok()
        .and_then(|answer| answer.get("error")?.as_str().map(str::to_owned))
        .unwrap_or_else(|| format!("{path}: {}", status.as_u16())))
}

/// Asks the supervisor for a new server process (`POST /api/restart`); 409 is a server nothing supervises.
pub fn restart(server: &str) -> Result<(), String> {
    post(server, "/api/restart", &serde_json::json!({}))
}

fn put(server: &str, path: &str, body: &serde_json::Value) -> Result<(), String> {
    AGENT
        .put(format!("{server}{path}"))
        .header("content-type", "application/json")
        .send(body.to_string())
        .map(drop)
        .map_err(plain)
}

fn post(server: &str, path: &str, body: &serde_json::Value) -> Result<(), String> {
    AGENT
        .post(format!("{server}{path}"))
        .header("content-type", "application/json")
        .send(body.to_string())
        .map(drop)
        .map_err(plain)
}

/// Whether a read of a stream failed for want of anything to read: ureq hands its own timeout over as an
/// `io::Error` of kind `Other`.
fn is_timeout(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::TimedOut
        || error
            .get_ref()
            .and_then(|source| source.downcast_ref::<ureq::Error>())
            .is_some_and(|source| matches!(source, ureq::Error::Timeout(_)))
}

/// How often a stream on the remote server asks whether the local one is back.
const RECHECK: Duration = if cfg!(test) {
    Duration::from_millis(200)
} else {
    Duration::from_secs(60)
};

/// Waits on a thread of its own, off the stream's, for `RECHECK` at a time until the stream ends (`ended` is
/// closed) or `stop` is set; once local is the pick (another stream made it) or answers, it is picked and `moved`
/// is flagged so the stream ends and opens on it.
fn back_to_local(servers: &Servers, ended: Receiver<()>, moved: &AtomicBool, stop: &AtomicBool) {
    while ended.recv_timeout(RECHECK) == Err(RecvTimeoutError::Timeout)
        && !stop.load(Ordering::Relaxed)
    {
        if servers.chosen().as_deref() == Some(servers.local()) || answers(servers.local()) {
            servers.choose(servers.local());
            moved.store(true, Ordering::Relaxed);
            return;
        }
    }
}

/// Follows one event stream (`path`, such as `/api/events?session=7`) on a thread of its own until
/// `stop` is set, opening it again after it drops (a server restart, or iOS closing it in the
/// background) one second later, then two, four, and every five, as `web/src/lib/stream.ts` does.
/// A connection that fails to open, or that goes silent for `READ_TIMEOUT`, picks the server again before the next
/// try, so a stream moves to the other server when the one in use goes away; any other drop after it opened does
/// not. A stream on the remote server looks at the local one every `RECHECK` and, once it answers, ends at the
/// server's next frame or heartbeat and opens again on it, once.
/// Each frame reaches `send` as `Ok`; a connection that fails or drops reaches it as `Err`, naming
/// the server. A frame this client cannot read is skipped. Both streams start with the whole state
/// on every connect.
// shortcut: a stop makes the stream send nothing more at once, but its socket closes at the next frame, heartbeat
// or read timeout; close it from here when switching sessions often makes that matter.
pub fn follow<T: DeserializeOwned>(
    servers: Servers,
    path: String,
    stop: Arc<AtomicBool>,
    send: impl Fn(Result<T, String>) + Send + 'static,
) {
    std::thread::spawn(move || {
        let mut failures = 0;
        while !stop.load(Ordering::Relaxed) {
            let moved = AtomicBool::new(false);
            // The first pick is `current`'s own probe: a failure right after it needs no second one.
            let fresh = servers.chosen().is_none();
            let server = servers.current();
            let dropped = match STREAMS
                .get(format!("{server}{path}"))
                .header("accept", "text/event-stream")
                .call()
            {
                Ok(response) => {
                    failures = 0;
                    let reader = BufReader::new(response.into_body().into_reader());
                    let (done, ended) = channel();
                    let read = std::thread::scope(|scope| {
                        if server != servers.local() {
                            scope.spawn(|| back_to_local(&servers, ended, &moved, &stop));
                        }
                        let read = sse::read(reader, |data| {
                            // A stream that was stopped says nothing more: its frames are of a server no longer asked.
                            if stop.load(Ordering::Relaxed) || moved.load(Ordering::Relaxed) {
                                return false;
                            }
                            if let Ok(event) = serde_json::from_str(data) {
                                send(Ok(event));
                            }
                            true
                        });
                        drop(done);
                        read
                    });
                    match read.err() {
                        None => "the server closed the stream".to_owned(),
                        Some(error) => {
                            // Silence for longer than a heartbeat: the server may be gone, and the other one
                            // may be the one that answers.
                            if is_timeout(&error) {
                                servers.reprobe();
                            }
                            plain_io(&error)
                        }
                    }
                }
                Err(error) => {
                    if !fresh {
                        servers.reprobe();
                    }
                    plain(error)
                }
            };
            if stop.load(Ordering::Relaxed) {
                return;
            }
            // Leaving the remote server for the local one is no failure: open on it at once, saying nothing.
            if moved.load(Ordering::Relaxed) {
                continue;
            }
            send(Err(dropped));
            std::thread::sleep(Duration::from_millis((1000 << failures.min(3)).min(5000)));
            failures += 1;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, Write};
    use std::net::TcpListener;
    use std::sync::atomic::AtomicUsize;

    /// A server that answers every request with `200` and `{}`, on a free port.
    fn answering() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                while reader.read_line(&mut line).is_ok_and(|n| n > 0) && line.trim() != "" {
                    line.clear();
                }
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{}",
                );
            }
        });
        url
    }

    #[test]
    fn a_message_the_server_refuses_is_said_in_web_s_words() {
        let (url, _) = crate::stub::answering(400, r#"{"error":"no"}"#);
        assert_eq!(
            send(&url, 1, "hi", &[], None).unwrap_err(),
            "the server refused the message"
        );
        // Any other call says what the status was.
        let (url, _) = crate::stub::answering(503, "{}");
        assert_eq!(
            history(&url, 1, 5).unwrap_err(),
            "the server refused the request (503)"
        );
    }

    #[test]
    fn a_refused_connection_reaches_a_caller_as_one_short_sentence() {
        // Nothing listens on the discard port.
        let said = send("http://127.0.0.1:9", 1, "hi", &[], None).unwrap_err();
        assert_eq!(said, "the server did not answer");
        let said = history("http://127.0.0.1:9", 1, 5).unwrap_err();
        assert_eq!(said, "the server did not answer");
    }

    #[test]
    fn a_file_goes_up_as_the_raw_body_with_its_name_uri_encoded_in_a_header() {
        let (url, requests) = crate::stub::answering(
            201,
            r#"{"path":"/data/uploads/1-my shot.png","name":"my shot.png","size":5,"mime":"image/png"}"#,
        );
        let saved = upload(&url, "my shot ü/é!'().png", vec![1, 2, 3, 4, 5]).unwrap();
        let request = crate::stub::next(&requests);
        assert_eq!(request.line, "POST /api/files HTTP/1.1");
        // As `encodeURIComponent` writes it: the server's `decodeURIComponent` reads it back.
        assert_eq!(
            request.header("x-filename"),
            Some("my%20shot%20%C3%BC%2F%C3%A9!'().png")
        );
        assert_eq!(request.header("content-length"), Some("5"));
        assert_eq!(request.body, [1, 2, 3, 4, 5]);
        assert_eq!(
            (saved.path.as_str(), saved.size),
            ("/data/uploads/1-my shot.png", 5.0)
        );

        // A refusal (the server's 413 for a body that is too large) is an error, not a path.
        let (url, _) = crate::stub::answering(413, r#"{"error":"body is too large"}"#);
        assert!(upload(&url, "big.bin", vec![0]).is_err());
    }

    /// A server that opens the event stream (its headers) and then says nothing, and never answers anything else:
    /// one that vanished without closing its sockets.
    fn silent() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let mut held = Vec::new();
            for mut stream in listener.incoming().flatten() {
                let mut line = String::new();
                let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
                let _ = reader.read_line(&mut line);
                if line.contains("/api/sessions/events") {
                    let _ = stream
                        .write_all(b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n\r\n");
                }
                held.push((stream, reader));
            }
        });
        url
    }

    #[test]
    fn a_stream_whose_server_goes_silent_is_given_up_and_moves_to_the_one_that_answers() {
        let (up, requests) = crate::stub::answering(200, "{}");
        let silent = silent();
        let servers = Servers::new(&silent, Some(&up));
        servers.choose(&silent);
        let stop = Arc::new(AtomicBool::new(false));
        follow::<serde_json::Value>(
            servers.clone(),
            "/api/sessions/events".to_owned(),
            stop.clone(),
            |_| {},
        );
        // The read waits `READ_TIMEOUT`, the pick is made again (the silent one gets 2 s to answer), and the
        // stream opens on the other.
        let deadline = std::time::Instant::now() + Duration::from_secs(15);
        let reached = std::iter::from_fn(|| {
            requests
                .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
                .ok()
        })
        .any(|request| request.line.starts_with("GET /api/sessions/events"));
        stop.store(true, Ordering::Relaxed);
        assert!(reached, "the stream never reached the server that answers");
        assert_eq!(servers.chosen(), Some(up));
    }

    /// A server of the event stream that says who it is in one frame and then only its heartbeat; its health
    /// check answers while `up` is set and fails otherwise. It counts the streams it was asked for.
    fn streaming(name: &'static str, up: Arc<AtomicBool>) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let streams = Arc::new(AtomicUsize::new(0));
        let counted = streams.clone();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let (up, counted) = (up.clone(), counted.clone());
                std::thread::spawn(move || {
                    let mut line = String::new();
                    let _ =
                        std::io::BufReader::new(stream.try_clone().unwrap()).read_line(&mut line);
                    if !up.load(Ordering::Relaxed) {
                        let _ = stream.write_all(b"HTTP/1.1 503 Down\r\ncontent-length: 0\r\n\r\n");
                    } else if line.contains("/api/health") {
                        let _ = stream.write_all(
                            b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{}",
                        );
                    } else {
                        counted.fetch_add(1, Ordering::Relaxed);
                        let head = format!(
                            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n\r\ndata: {{\"from\":\"{name}\"}}\n\n"
                        );
                        let _ = stream.write_all(head.as_bytes());
                        while stream.write_all(b": heartbeat\n\n").is_ok() {
                            std::thread::sleep(Duration::from_millis(50));
                        }
                    }
                });
            }
        });
        (url, streams)
    }

    #[test]
    fn a_stream_on_the_remote_server_moves_once_to_the_local_one_when_it_answers() {
        let (local_up, remote_up) = (
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(true)),
        );
        let (local, on_local) = streaming("local", local_up.clone());
        let (remote, on_remote) = streaming("remote", remote_up);
        let servers = Servers::new(&local, Some(&remote));
        servers.choose(&remote);
        let (told, frames) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        follow::<serde_json::Value>(
            servers.clone(),
            "/api/events".to_owned(),
            stop.clone(),
            move |frame| {
                let _ = told
                    .send(frame.map(|event| event["from"].as_str().unwrap_or_default().to_owned()));
            },
        );
        let next = || frames.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(next(), Ok("remote".to_owned()));

        // Local is down through several rechecks: the stream stays where it is.
        std::thread::sleep(RECHECK * 3);
        assert_eq!(
            (
                on_remote.load(Ordering::Relaxed),
                on_local.load(Ordering::Relaxed)
            ),
            (1, 0)
        );

        local_up.store(true, Ordering::Relaxed);
        assert_eq!(next(), Ok("local".to_owned()), "no error between the two");
        assert_eq!(servers.chosen(), Some(local));
        std::thread::sleep(RECHECK * 3);
        stop.store(true, Ordering::Relaxed);
        assert_eq!(
            (
                on_remote.load(Ordering::Relaxed),
                on_local.load(Ordering::Relaxed)
            ),
            (1, 1)
        );
        assert!(frames.try_recv().is_err(), "nothing else was said");
    }

    // Nothing listens on the discard port, so a connection to it is refused at once.
    const DOWN: &str = "http://127.0.0.1:9";

    #[test]
    fn a_query_value_keeps_unreserved_characters_and_escapes_the_rest_byte_by_byte() {
        assert_eq!(query_value("a b/ü.png"), "a%20b%2F%C3%BC.png");
        assert_eq!(query_value("Az09-_.~"), "Az09-_.~");
    }

    #[test]
    fn a_command_waits_as_long_as_the_server_takes_and_the_other_calls_give_up_after_15_seconds() {
        let wait = |agent: &ureq::Agent| {
            let timeouts = agent.config().timeouts();
            (timeouts.global, timeouts.recv_response, timeouts.connect)
        };
        let (global, recv, connect) = wait(&COMMANDS);
        assert_eq!((global, recv), (None, None));
        assert_eq!(
            connect,
            Some(Duration::from_secs(10)),
            "a server that is not there is still found out"
        );
        let (global, recv, _) = wait(&AGENT);
        assert_eq!(
            (global, recv),
            (Some(Duration::from_secs(15)), Some(Duration::from_secs(15)))
        );
    }

    #[test]
    fn a_header_name_is_encoded_as_encode_uri_component_is() {
        // `encodeURIComponent` leaves these eight punctuation marks, a query value escapes the five it adds.
        assert_eq!(
            uri_component("a b!'()*~-_.é/?#&=+,;:@$"),
            "a%20b!'()*~-_.%C3%A9%2F%3F%23%26%3D%2B%2C%3B%3A%40%24"
        );
        assert_eq!(query_value("!'()*"), "%21%27%28%29%2A");
    }

    #[test]
    fn the_local_server_wins_when_both_answer_and_the_remote_is_the_fallback() {
        let (a, b) = (answering(), answering());
        assert_eq!(pick(&a, Some(&b)), Some(a.clone()));
        assert_eq!(pick(DOWN, Some(&b)), Some(b));
        assert_eq!(pick(DOWN, None), None);
        assert_eq!(pick(DOWN, Some(DOWN)), None);
    }

    #[test]
    fn the_first_pick_is_remembered_and_with_none_reachable_the_local_address_is_used() {
        let up = answering();
        let servers = Servers::new(DOWN, Some(&up));
        assert_eq!(servers.chosen(), None);
        assert_eq!(servers.current(), up);
        assert_eq!(servers.chosen(), Some(up));
        let none = Servers::new(DOWN, None);
        assert_eq!(none.current(), DOWN);
        assert_eq!(none.chosen(), None);
    }

    #[test]
    fn a_reprobe_moves_to_the_server_that_answers_and_keeps_the_last_pick_when_none_does() {
        let up = answering();
        let servers = Servers::new(DOWN, Some(&up));
        *servers.lock() = Some(DOWN.to_owned());
        assert_eq!(servers.reprobe(), up);

        let none = Servers::new(DOWN, Some(DOWN));
        *none.lock() = Some("x".to_owned());
        assert_eq!(none.reprobe(), "x");
        assert_eq!(none.chosen(), Some("x".to_owned()));
    }
}
