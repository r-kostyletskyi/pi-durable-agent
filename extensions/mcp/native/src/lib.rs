//! The native half of `web.tsx` and `web/client.ts`: the MCP chip in the status bar, read again every five
//! seconds, and its popover with one switch per server.

use pi_durable_agent_native_sdk::rune::{
    Color, El, Icon, Latest, ScrollSpec, Tx, col, icon, row, text,
};
use pi_durable_agent_native_sdk::rune_kit::{Placement, Popover, Spinner};
use pi_durable_agent_native_sdk::serde_json::{Value, json};
use pi_durable_agent_native_sdk::theme::{Theme, text as type_};
use pi_durable_agent_native_sdk::{
    Actions, DetailsCx, Half, Host, StatusItem, alert, serde_json, switch,
};
use serde::Deserialize;

/// Lucide's `plug`, as `lucide-react` 1.88.0 ships it (ISC, `LICENSE.lucide`).
static PLUG: Icon = Icon {
    name: "lucide-plug",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M12 22v-5"/><path d="M15 8V2"/><path d="M17 8a1 1 0 0 1 1 1v4a4 4 0 0 1-4 4h-4a4 4 0 0 1-4-4V9a1 1 0 0 1 1-1z"/><path d="M9 8V2"/></g>"#,
};

const REFRESH_S: f64 = 5.0;
/// Web's `size="menu"`: `w-72 p-1`.
const WIDTH: f32 = 288.0;
/// Web's `h-11`: three rows show, more scroll.
const ROW: f32 = 44.0;

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Status {
    Off,
    Connecting,
    Connected,
    Error,
}

#[derive(Clone, Debug, Deserialize)]
struct Server {
    name: String,
    /// The command or URL; never its arguments, environment or headers, which may hold secrets.
    target: String,
    status: Status,
    error: Option<String>,
    tools: u64,
}

#[derive(Clone, Debug, Deserialize)]
struct McpState {
    servers: Vec<Server>,
    problem: Option<String>,
}

type Answer = Result<McpState, String>;

#[derive(Default)]
struct Mcp {
    current: Option<McpState>,
    /// The first read has answered: a later failure keeps the last state and says nothing.
    loaded: bool,
    error: Option<String>,
    /// The server a change is on its way for.
    busy: Option<String>,
    open: bool,
    reads: Latest<Answer>,
    changes: Latest<Answer>,
    next_read: f64,
}

fn call(actions: &Actions, name: &str, args: &Value) -> Answer {
    let answer = actions.call("mcp", name, None, args)?;
    serde_json::from_value(answer).map_err(|_| "the MCP state is malformed".to_owned())
}

fn poll<S: Host>(s: &mut S, tx: &mut Tx) -> bool {
    let now = tx.clock();
    if now >= s.store_mut().get_mut::<Mcp>().next_read {
        let (actions, waker) = (s.actions(), s.waker());
        let held = s.store_mut().get_mut::<Mcp>();
        if let Some(waker) = waker {
            held.reads.set_waker(waker.clone());
            held.changes.set_waker(waker);
        }
        held.reads
            .request(actions, |actions| call(&actions, "state", &Value::Null));
        // Pushed out until this read answers.
        held.next_read = f64::INFINITY;
    }
    let held = s.store_mut().get_mut::<Mcp>();
    let mut changed = false;
    if let Some(answer) = held.reads.take() {
        match answer {
            Ok(found) => {
                if !held.loaded {
                    held.loaded = true;
                    held.error = None;
                }
                held.current = Some(found);
                changed = true;
            }
            Err(error) if !held.loaded => {
                held.error = Some(error);
                changed = true;
            }
            Err(_) => {}
        }
        held.next_read = now + REFRESH_S;
    }
    if let Some(answer) = held.changes.take() {
        match answer {
            Ok(found) => held.current = Some(found),
            Err(error) => held.error = Some(error),
        }
        held.busy = None;
        changed = true;
    }
    if held.next_read.is_finite() {
        tx.wake_at(held.next_read);
    }
    changed
}

fn change<S: Host>(s: &mut S, name: String, enabled: bool) {
    let actions = s.actions();
    let held = s.store_mut().get_mut::<Mcp>();
    if held.busy.is_some() {
        return;
    }
    held.busy = Some(name.clone());
    held.error = None;
    held.changes.request(actions, move |actions| {
        call(
            &actions,
            "toggle",
            &json!({ "name": name, "enabled": enabled }),
        )
    });
}

fn tone(t: &Theme, on: &[&Server]) -> Color {
    if on.iter().any(|server| server.status == Status::Error) {
        t.danger
    } else if on.iter().any(|server| server.status == Status::Connecting) {
        t.warn
    } else if on.is_empty() {
        t.faint
    } else {
        t.ok
    }
}

fn detail(server: &Server) -> String {
    match server.status {
        Status::Off => "off".to_owned(),
        Status::Connected => format!("{} tools", server.tools),
        Status::Error => server.error.clone().unwrap_or_else(|| "failed".to_owned()),
        Status::Connecting => "connecting…".to_owned(),
    }
}

fn server_row<S: Host>(t: &Theme, server: &Server, busy: Option<&str>) -> El {
    let failed = server.status == Status::Error;
    let mut line = row().child(
        text(detail(server))
            .font(type_::META)
            .color(if failed { t.danger } else { t.muted })
            .max_lines(1),
    );
    if !failed {
        line = line.child(
            text(format!(" · {}", server.target))
                .font(type_::CODE)
                .color(t.faint)
                .max_lines(1)
                .shrink(),
        );
    }
    let name = server.name.clone();
    let on = server.status != Status::Off;
    row()
        .key(format!("mcp/{}", server.name))
        .w_full()
        .h(ROW)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .hover_fill(t.raised)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(
                    text(server.name.clone())
                        .font(type_::META)
                        .color(t.ink)
                        .max_lines(1),
                )
                .child(line.clip_rounded(0.0)),
        )
        .children(
            (busy == Some(server.name.as_str()))
                .then(|| Spinner::new().size(12.0).color(t.faint).build(t.kit())),
        )
        .child(switch::view(
            t,
            format!("mcp/{}/switch", server.name),
            server.name.clone(),
            on,
            move |s: &mut S| change(s, name.clone(), !on),
        ))
}

fn view<S: Host>(s: &S, layer: &mut Vec<El>) -> Option<El> {
    let held = s.store().get::<Mcp>()?;
    let current = held.current.as_ref()?;
    let t = s.theme();
    let on: Vec<&Server> = current
        .servers
        .iter()
        .filter(|server| server.status != Status::Off)
        .collect();
    let title = format!("MCP: {} of {} servers on", on.len(), current.servers.len());
    let chip = row()
        .key("mcp")
        .role("button")
        .label(title.clone())
        .help(title)
        .px(6.0)
        .py(2.0)
        .gap(6.0)
        .center_y()
        .fill(if held.open {
            t.sunken
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(t.sunken)
        .focusable(true)
        .keyboard_focus_only()
        .press_on_return()
        .on_press(|s: &mut S, _: &mut Tx| {
            let held = s.store_mut().get_mut::<Mcp>();
            held.open = !held.open;
        })
        .child(icon(&PLUG, 14.0).color(tone(t, &on)))
        .child(text("MCP").font(type_::META).color(t.ink))
        .child(
            text(format!("{}/{}", on.len(), current.servers.len()))
                .font(type_::CODE)
                .color(t.muted),
        );
    let problem = held.error.as_deref().or(current.problem.as_deref());
    let busy = held.busy.as_deref();
    let body = col()
        .w_full()
        .children(problem.map(|problem| alert::view(t, problem)))
        .children((current.servers.is_empty() && problem.is_none()).then(|| {
            text("No servers in mcp.json.")
                .font(type_::META)
                .color(t.faint)
                .px(8.0)
                .py(6.0)
        }))
        .child(
            col()
                .w_full()
                .max_h(ROW * 3.0)
                .scroll(ScrollSpec::default())
                .children(
                    current
                        .servers
                        .iter()
                        .map(|server| server_row::<S>(t, server, busy)),
                ),
        );
    Some(
        Popover::new("mcp-popover")
            .label("MCP servers")
            .trigger(chip)
            .open(held.open)
            .placement(Placement::Top)
            .width(WIDTH)
            .padding(4.0)
            .close_on_escape(true)
            .focus_return(true)
            .on_close(|s: &mut S| s.store_mut().get_mut::<Mcp>().open = false)
            .child(body)
            .build(t.kit(), layer),
    )
}

/// `details.tsx`: the servers from mcp.json, each with a switch.
fn details<S: Host>(s: &S, cx: &DetailsCx) -> El {
    let t = s.theme();
    if !(cx.enabled && cx.installed) {
        return text("Turn the extension on to see its servers.")
            .font(type_::META)
            .color(t.muted);
    }
    let Some(held) = s.store().get::<Mcp>() else {
        return Spinner::new().size(14.0).color(t.faint).build(t.kit());
    };
    let Some(current) = &held.current else {
        return match &held.error {
            Some(error) => alert::view(t, error),
            None => Spinner::new().size(14.0).color(t.faint).build(t.kit()),
        };
    };
    let busy = held.busy.as_deref();
    col()
        .w_full()
        .gap(12.0)
        .children(
            current
                .problem
                .as_deref()
                .map(|problem| alert::view(t, problem)),
        )
        .children(
            (current.servers.is_empty() && current.problem.is_none()).then(|| {
                text("No servers in mcp.json.")
                    .font(type_::META)
                    .color(t.muted)
            }),
        )
        .children(current.servers.iter().map(|server| {
            let name = server.name.clone();
            let on = server.status != Status::Off;
            row()
                .key(format!("mcp-details/{}", server.name))
                .w_full()
                .gap(12.0)
                .center_y()
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .child(
                            text(server.name.clone())
                                .font(type_::INTERFACE)
                                .color(t.ink),
                        )
                        .child(
                            text(server.target.clone())
                                .font(type_::CODE)
                                .color(t.faint)
                                .max_lines(1),
                        )
                        .child(text(detail(server)).font(type_::META).color(
                            if server.status == Status::Error {
                                t.danger
                            } else {
                                t.muted
                            },
                        )),
                )
                .children(
                    (busy == Some(server.name.as_str()))
                        .then(|| Spinner::new().size(12.0).color(t.faint).build(t.kit())),
                )
                .child(switch::view(
                    t,
                    format!("mcp-details/{}/switch", server.name),
                    server.name.clone(),
                    on,
                    move |s: &mut S| change(s, name.clone(), !on),
                ))
        }))
        .children(
            // A failure after the first read, a refused switch included, says so under the list.
            held.error.as_deref().map(|error| alert::view(t, error)),
        )
}

pub fn half<S: Host>() -> Half<S> {
    Half {
        status: vec![StatusItem {
            id: "servers",
            slot: "end",
            order: 0,
            view: view::<S>,
        }],
        details: Some(details::<S>),
        poll: Some(poll::<S>),
        ..Half::default()
    }
}
