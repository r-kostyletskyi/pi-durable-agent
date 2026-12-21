//! One tab's traffic with the server, off the UI thread: a reader that attaches (`open`) and then long-polls
//! `read`, and a writer that sends keys and sizes in the order they were made.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use pi_durable_agent_native_sdk::Actions;
use pi_durable_agent_native_sdk::rune::Waker;
use pi_durable_agent_native_sdk::serde_json::{self, Value, json};
use serde::Deserialize;

/// Under the native client's 15-second request timeout, so an idle read answers `null` instead of failing.
const WAIT_MS: u64 = 10_000;
/// Web's retry after a failed read.
const RETRY: Duration = Duration::from_secs(2);
/// What the server answers for a tab whose shell it no longer holds (`refs.ts`'s `GONE`).
pub const GONE: &str = "no shell is running";

#[derive(Debug, Deserialize)]
pub struct Output {
    pub seq: u64,
    pub data: String,
    pub exited: bool,
    /// The size the shell has now, which the page that resized it last chose; a server before it says none.
    #[serde(default)]
    pub cols: Option<u16>,
    #[serde(default)]
    pub rows: Option<u16>,
}

impl Output {
    pub fn size(&self) -> Option<(u16, u16)> {
        self.cols.zip(self.rows)
    }
}

/// What the reader brings back.
pub enum Came {
    /// The answer to `open`: the scrollback to replay, or why the tab could not be attached.
    Opened(Result<Output, String>),
    Output(Output),
    /// A read failed; the reader tries again from the same place, unless the shell is gone.
    Failed(String),
}

enum Sent {
    Write(String),
    Resize(u16, u16),
}

pub struct Link {
    sent: Sender<Sent>,
    came: Receiver<Came>,
    stop: Arc<AtomicBool>,
}

fn call(actions: &Actions, session: u64, name: &str, args: &Value) -> Result<Value, String> {
    actions.call("terminal", name, Some(session), args)
}

impl Link {
    pub fn start(
        actions: Actions,
        session: u64,
        tab: u64,
        (cols, rows): (u16, u16),
        waker: Option<Waker>,
    ) -> Link {
        let stop = Arc::new(AtomicBool::new(false));
        let (sent, outbox) = mpsc::channel::<Sent>();
        let (inbox, came) = mpsc::channel::<Came>();
        let wake = move || {
            if let Some(waker) = &waker {
                waker();
            }
        };
        {
            let (actions, stop, wake) = (actions.clone(), stop.clone(), wake.clone());
            thread::spawn(move || {
                let opened = call(
                    &actions,
                    session,
                    "open",
                    &json!({ "tab": tab, "cols": cols, "rows": rows }),
                )
                .and_then(|answer| {
                    serde_json::from_value::<Output>(answer)
                        .map_err(|_| "the open answer is malformed".to_owned())
                });
                let mut after = match &opened {
                    Ok(output) if !output.exited => output.seq,
                    _ => {
                        let _ = inbox.send(Came::Opened(opened));
                        wake();
                        return;
                    }
                };
                if inbox.send(Came::Opened(opened)).is_err() {
                    return;
                }
                wake();
                while !stop.load(Ordering::Relaxed) {
                    let args = json!({ "tab": tab, "after": after, "wait": WAIT_MS });
                    let came = match call(&actions, session, "read", &args) {
                        Ok(Value::Null) => continue,
                        Ok(answer) => match serde_json::from_value::<Output>(answer) {
                            Ok(output) => {
                                after = output.seq;
                                Came::Output(output)
                            }
                            Err(_) => Came::Failed("the read answer is malformed".to_owned()),
                        },
                        Err(error) => Came::Failed(error),
                    };
                    let ended = match &came {
                        Came::Output(output) => output.exited,
                        Came::Failed(error) => error.contains(GONE),
                        Came::Opened(_) => false,
                    };
                    let retry = matches!(came, Came::Failed(_));
                    if inbox.send(came).is_err() {
                        return;
                    }
                    wake();
                    if ended {
                        return;
                    }
                    if retry {
                        thread::sleep(RETRY);
                    }
                }
            });
        }
        thread::spawn(move || {
            // Ends when the link is dropped: its sender goes with it.
            for each in outbox {
                let (name, args) = match each {
                    Sent::Write(data) => ("write", json!({ "tab": tab, "data": data })),
                    Sent::Resize(cols, rows) => {
                        ("resize", json!({ "tab": tab, "cols": cols, "rows": rows }))
                    }
                };
                // A lost key or size is not worth a toast: the reader reports a shell that is gone.
                let _ = call(&actions, session, name, &args);
            }
        });
        Link { sent, came, stop }
    }

    pub fn write(&self, data: String) {
        if !data.is_empty() {
            let _ = self.sent.send(Sent::Write(data));
        }
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        let _ = self.sent.send(Sent::Resize(cols, rows));
    }

    /// What the reader brought since the last look.
    pub fn take(&self) -> Vec<Came> {
        self.came.try_iter().collect()
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        // The reader sees it after its current read, at most `WAIT_MS` later.
        self.stop.store(true, Ordering::Relaxed);
    }
}
