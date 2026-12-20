//! The server's HTTP API, as this client calls it. Every call blocks: run it off the UI thread.

use std::io::BufReader;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::de::DeserializeOwned;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::prefs::Prefs;
use crate::protocol::ClientHistory;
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
    /// `ios-device.sh` builds them in), else this Mac's server and no remote.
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

    /// The server in use, probing for it the first time. Blocks: run it off the UI thread.
    pub fn current(&self) -> String {
        self.chosen().unwrap_or_else(|| self.reprobe())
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
        .find(|url| PROBE.get(format!("{url}/api/health")).call().is_ok())
        .map(str::to_owned)
}

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| agent(Some(Duration::from_secs(15))));
// A server that does not answer in this long is not the one to use.
static PROBE: LazyLock<ureq::Agent> = LazyLock::new(|| agent(Some(Duration::from_secs(2))));
// An event stream stays open for as long as it is watched: only connecting has a deadline.
static STREAMS: LazyLock<ureq::Agent> = LazyLock::new(|| agent(None));

fn agent(global: Option<Duration>) -> ureq::Agent {
    // The OS's own TLS and trust store, so a certificate the device trusts (mkcert's on the LAN) is trusted here.
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(global)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(15)))
        .build()
        .into()
}

/// Sends a message to a session; `mode` is how it joins a run already going (`SendMode`).
pub fn send(server: &str, session: u64, text: &str, mode: Option<&str>) -> Result<(), String> {
    let mut body = serde_json::json!({ "session": session, "text": text, "files": [] });
    if let Some(mode) = mode {
        body["mode"] = mode.into();
    }
    post(server, "/api/messages", &body)
}

/// The page of entries older than `before` (`GET /api/history`), oldest first.
pub fn history(server: &str, session: u64, before: u64) -> Result<ClientHistory, String> {
    let mut response = AGENT
        .get(format!(
            "{server}/api/history?session={session}&before={before}"
        ))
        .call()
        .map_err(|error| error.to_string())?;
    // A page carries whole entries, tool output included: more than ureq's default 10 MB is not a page.
    let body = response
        .body_mut()
        .with_config()
        .limit(64 << 20)
        .read_to_string()
        .map_err(|error| error.to_string())?;
    serde_json::from_str(&body).map_err(|error| error.to_string())
}

/// The body of a GET, as bytes: a picture. A body over `max` bytes is an error, not a truncated picture.
pub fn bytes(server: &str, path: &str, max: usize) -> Result<Vec<u8>, String> {
    let mut response = AGENT
        .get(format!("{server}{path}"))
        .call()
        .map_err(|error| error.to_string())?;
    response
        .body_mut()
        .with_config()
        .limit(max as u64)
        .read_to_vec()
        .map_err(|error| error.to_string())
}

/// `text` as a URL query value: everything but unreserved characters as `%XX`.
pub fn query_value(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

/// Stops the session's run.
pub fn abort(server: &str, session: u64) -> Result<(), String> {
    post(
        server,
        "/api/abort",
        &serde_json::json!({ "session": session }),
    )
}

fn post(server: &str, path: &str, body: &serde_json::Value) -> Result<(), String> {
    AGENT
        .post(format!("{server}{path}"))
        .header("content-type", "application/json")
        .send(body.to_string())
        .map(drop)
        .map_err(|error| error.to_string())
}

/// Follows one event stream (`path`, such as `/api/events?session=7`) on a thread of its own until
/// `stop` is set, opening it again after it drops (a server restart, or iOS closing it in the
/// background) one second later, then two, four, and every five, as `web/src/lib/stream.ts` does.
/// A connection that fails to open picks the server again before the next try, so a stream moves to
/// the other server when the one in use goes away; a drop after it opened does not.
/// Each frame reaches `send` as `Ok`; a connection that fails or drops reaches it as `Err`, naming
/// the server. A frame this client cannot read is skipped. Both streams start with the whole state
/// on every connect.
// shortcut: a stop waits for the stream's next frame or heartbeat (45 s at most) to close the
// socket; close it from here when switching sessions often makes that matter.
pub fn follow<T: DeserializeOwned>(
    servers: Servers,
    path: String,
    stop: Arc<AtomicBool>,
    send: impl Fn(Result<T, String>) + Send + 'static,
) {
    std::thread::spawn(move || {
        let mut failures = 0;
        while !stop.load(Ordering::Relaxed) {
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
                    let read = sse::read(reader, |data| {
                        if let Ok(event) = serde_json::from_str(data) {
                            send(Ok(event));
                        }
                        !stop.load(Ordering::Relaxed)
                    });
                    read.err().map_or_else(
                        || "the server closed the stream".to_owned(),
                        |error| error.to_string(),
                    )
                }
                Err(error) => {
                    if !fresh {
                        servers.reprobe();
                    }
                    error.to_string()
                }
            };
            if stop.load(Ordering::Relaxed) {
                return;
            }
            send(Err(format!("{server}: {dropped}")));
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

    // Nothing listens on the discard port, so a connection to it is refused at once.
    const DOWN: &str = "http://127.0.0.1:9";

    #[test]
    fn a_query_value_keeps_unreserved_characters_and_escapes_the_rest_byte_by_byte() {
        assert_eq!(query_value("a b/ü.png"), "a%20b%2F%C3%BC.png");
        assert_eq!(query_value("Az09-_.~"), "Az09-_.~");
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
