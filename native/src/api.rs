//! The server's HTTP API, as this client calls it. Every call blocks: run it off the UI thread.

use std::sync::LazyLock;
use std::time::Duration;

use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::protocol::{SessionList, SessionSummary};

/// Where the server is: `PI_DURABLE_URL` when the app starts, else the one it was built with (an
/// iPhone app has no environment, so `ios-device.sh` builds the address in), else this Mac.
pub fn server() -> String {
    let url = std::env::var("PI_DURABLE_URL")
        .ok()
        .or(option_env!("PI_DURABLE_URL").map(str::to_owned))
        .unwrap_or_else(|| "http://127.0.0.1:8788".to_owned());
    url.trim_end_matches('/').to_owned()
}

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into()
});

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
