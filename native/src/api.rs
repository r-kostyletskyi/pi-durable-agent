//! The server's HTTP API, as this client calls it. Every call blocks: run it off the UI thread.

use std::io::BufReader;
use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::protocol::{ServerEvent, SessionList, SessionSummary};
use crate::sse;

/// Where the server is: `PI_DURABLE_URL` when the app starts, else the one it was built with (an
/// iPhone app has no environment, so `ios-device.sh` builds the address in), else this Mac.
pub fn server() -> String {
    let url = std::env::var("PI_DURABLE_URL")
        .ok()
        .or(option_env!("PI_DURABLE_URL").map(str::to_owned))
        .unwrap_or_else(|| "http://127.0.0.1:8788".to_owned());
    url.trim_end_matches('/').to_owned()
}

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| agent(Some(Duration::from_secs(15))));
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

/// Every row of the session list.
pub fn sessions(server: &str) -> Result<Vec<SessionSummary>, String> {
    let body = AGENT
        .get(format!("{server}/api/sessions"))
        .call()
        .and_then(|mut response| response.body_mut().read_to_string())
        .map_err(|error| error.to_string())?;
    let list: SessionList = serde_json::from_str(&body).map_err(|error| error.to_string())?;
    Ok(list.sessions)
}

/// Sends a message to a session; `mode` is how it joins a run already going (`SendMode`).
pub fn send(server: &str, session: u64, text: &str, mode: Option<&str>) -> Result<(), String> {
    let mut body = serde_json::json!({ "session": session, "text": text, "files": [] });
    if let Some(mode) = mode {
        body["mode"] = mode.into();
    }
    post(server, "/api/messages", &body)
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

/// Follows one session's `GET /api/events` on a thread of its own until `stop` is set, opening it
/// again after it drops (a server restart, or iOS closing it in the background) one second later,
/// then two, four, and every five, as `web/src/lib/stream.ts` does. Every reconnect starts with a
/// fresh `hello`. A frame this client cannot read is skipped.
// shortcut: a stop waits for the stream's next frame or heartbeat (45 s at most) to close the
// socket; close it from here when switching sessions often makes that matter.
pub fn follow(
    server: String,
    session: u64,
    stop: Arc<AtomicBool>,
    send: impl Fn(ServerEvent) + Send + 'static,
) {
    std::thread::spawn(move || {
        let url = format!("{server}/api/events?session={session}");
        let mut failures = 0;
        while !stop.load(Ordering::Relaxed) {
            if let Ok(response) = STREAMS
                .get(&url)
                .header("accept", "text/event-stream")
                .call()
            {
                failures = 0;
                let reader = BufReader::new(response.into_body().into_reader());
                let _ = sse::read(reader, |data| {
                    if let Ok(event) = serde_json::from_str(data) {
                        send(event);
                    }
                    !stop.load(Ordering::Relaxed)
                });
            }
            if stop.load(Ordering::Relaxed) {
                return;
            }
            std::thread::sleep(Duration::from_millis((1000 << failures.min(3)).min(5000)));
            failures += 1;
        }
    });
}
