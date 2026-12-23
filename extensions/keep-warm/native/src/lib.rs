//! The native half of `web.tsx`: the warm chip in the status bar, read every minute, and its popover with the
//! switch, where the cache stands, and the conversations a ping is coming for.

use pi_durable_agent_native_sdk::format::{ago, clock, tokens};
use pi_durable_agent_native_sdk::rune::{
    Color, El, Icon, Latest, ScrollSpec, Tx, col, el, icon, row, text,
};
use pi_durable_agent_native_sdk::rune_kit::{Placement, Popover};
use pi_durable_agent_native_sdk::serde_json::{self, Value, json};
use pi_durable_agent_native_sdk::theme::{Theme, text as type_};
use pi_durable_agent_native_sdk::{
    Actions, Half, Host, StatusItem, Tone, icon_button, popover, switch,
};
use serde::Deserialize;

/// Lucide's `flame` and `x`, as `lucide-react` 1.88.0 ships them (ISC, `LICENSE.lucide`).
static FLAME: Icon = Icon {
    name: "lucide-flame",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M12 3q1 4 4 6.5t3 5.5a1 1 0 0 1-14 0 5 5 0 0 1 1-3 1 1 0 0 0 5 0c0-2-1.5-3-1.5-5q0-2 2.5-4"/></g>"#,
};
static X: Icon = Icon {
    name: "lucide-x",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></g>"#,
};

const POLL_S: f64 = 60.0;
/// `refs.ts`'s `TTL`: the cache is warm for an hour after the last request on it.
const TTL: f64 = 60.0 * 60_000.0;
/// Web's `size="panel"` popover.
const WIDTH: f32 = 320.0;
/// shortcut: web caps the popover at 70% of the window's height; a half is not told the window's size, so this
/// is 70% of a 720-point window. Upgrade when `Host` says the window's size.
const MAX_HEIGHT: f32 = 504.0;

#[derive(Clone, Debug, Deserialize)]
struct Ping {
    at: f64,
    read: Option<f64>,
    write: Option<f64>,
    error: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WarmSession {
    id: u64,
    label: String,
    next_at: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WarmState {
    on: bool,
    last_request: Option<f64>,
    next_at: Option<f64>,
    last: Option<Ping>,
    #[serde(default)]
    sessions: Vec<WarmSession>,
}

/// An answer, the session it is for, and the toast a stop says.
type Answer = (u64, Result<WarmState, String>, Option<String>);

#[derive(Default)]
struct Warm {
    session: Option<u64>,
    warm: Option<WarmState>,
    open: bool,
    next_read: f64,
    answers: Latest<Answer>,
    /// The chip's tooltip and what it was read from (the last request, and whether the cache was warm): a local
    /// clock reads the OS's zone file, too slow for every frame.
    help: Option<((Option<f64>, bool), String)>,
}

fn call(actions: &Actions, name: &str, session: u64, args: &Value) -> Result<WarmState, String> {
    let answer = actions.call("keep-warm", name, Some(session), args)?;
    serde_json::from_value(answer).map_err(|_| "Invalid keep-warm state".to_owned())
}

/// Where the cache stands: warm until the hour after the last request ends, else cold.
fn cache_line(warm: &WarmState, now: f64) -> String {
    let Some(last) = warm.last_request else {
        return "No request on the cache yet".to_owned();
    };
    let until = last + TTL;
    if until > now {
        format!("Warm until {}", clock(until))
    } else {
        format!("Cold since {}", clock(until))
    }
}

/// Why no ping is coming, or when the next one is.
fn next_line(warm: &WarmState, now: f64) -> String {
    if !warm.on {
        return "Off".to_owned();
    }
    if let Some(next) = warm.next_at {
        return format!("Next ping {}", clock(now.max(next)));
    }
    let failed_since = match (&warm.last, warm.last_request) {
        (Some(last), Some(request)) => last.error.is_some() && last.at >= request,
        _ => false,
    };
    if failed_since {
        return "Waiting for the next answer".to_owned();
    }
    if warm
        .last_request
        .is_some_and(|request| request + TTL <= now)
    {
        return "Cache is cold".to_owned();
    }
    "Stopped: no input from you for 8 h".to_owned()
}

fn poll<S: Host>(s: &mut S, tx: &mut Tx) -> bool {
    let session = s.session();
    let clock = tx.clock();
    let now = s.now();
    let (actions, waker) = (s.actions(), s.waker());
    let held = s.store_mut().get_mut::<Warm>();
    if let Some(waker) = waker {
        held.answers.set_waker(waker);
    }
    let mut changed = false;
    if held.session != session {
        held.session = session;
        held.warm = None;
        held.open = false;
        held.next_read = 0.0;
        changed = true;
    }
    if let Some(id) = session
        && clock >= held.next_read
    {
        held.next_read = clock + POLL_S;
        held.answers.request(actions, move |actions| {
            (id, call(&actions, "state", id, &Value::Null), None)
        });
    }
    tx.wake_at(held.next_read);
    if let Some((id, answer, said)) = held.answers.take()
        && Some(id) == held.session
    {
        // A failed read keeps the last state; the next one asks again.
        match (answer, said) {
            (Ok(found), said) => {
                held.warm = Some(found);
                if let Some(said) = said {
                    s.toast(tx, Tone::Success, said);
                }
            }
            (Err(_), Some(_)) => {
                // The row stays where it was; the next poll asks again.
                s.notify(
                    tx,
                    "Could not stop warming that session. Please try again.".to_owned(),
                );
            }
            (Err(_), None) => {}
        }
        changed = true;
    }
    // Read again when the state or the side of the hour it is on changes; a poll comes at least every minute.
    let held = s.store_mut().get_mut::<Warm>();
    if let Some(warm) = &held.warm {
        let from = (
            warm.last_request,
            warm.last_request.is_some_and(|last| last + TTL > now),
        );
        if held.help.as_ref().is_none_or(|(read, _)| *read != from) {
            let help = format!("Keep warm: {}", cache_line(warm, now).to_lowercase());
            held.help = Some((from, help));
            changed = true;
        }
    }
    changed
}

fn request<S: Host>(s: &mut S, name: &'static str, args: Value, said: Option<String>) {
    let Some(id) = s.session() else {
        return;
    };
    let actions = s.actions();
    s.store_mut()
        .get_mut::<Warm>()
        .answers
        .request(actions, move |actions| {
            (id, call(&actions, name, id, &args), said)
        });
}

fn warming<S: Host>(t: &Theme, rows: &[WarmSession], current: u64) -> El {
    col()
        .w_full()
        .pt(8.0)
        .mt(8.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.edge_soft)
        .child(text("Warming").font(type_::CODE).color(t.faint).pb(4.0))
        .children(rows.iter().map(|each| {
            let (id, label) = (each.id, each.label.clone());
            let name = text(each.label.clone())
                .font(type_::CODE)
                .max_lines(1)
                .grow(1.0)
                .min_w(0.0);
            // The conversation the user is in: listed, but not a link.
            let name = if each.id == current {
                name.color(t.ink)
            } else {
                name.color(t.muted)
                    .role("link")
                    .focusable(true)
                    .keyboard_focus_only()
                    .press_on_return()
                    .on_press(move |s: &mut S, _: &mut Tx| {
                        s.store_mut().get_mut::<Warm>().open = false;
                        s.open_session(id);
                    })
            };
            let stop = format!("Stop warming {}", each.label);
            row()
                .key(format!("warm/{}", each.id))
                .w_full()
                .gap(8.0)
                .center_y()
                .child(name)
                .child(text(clock(each.next_at)).font(type_::CODE).color(t.faint))
                .child(
                    icon_button::view(
                        t,
                        &format!("warm/{}/stop", each.id),
                        &stop,
                        &X,
                        icon_button::ICON_SM,
                        None,
                    )
                    .help(format!(
                        "Stop warming {} until you write in it again",
                        each.label
                    ))
                    .on_press(move |s: &mut S, _: &mut Tx| {
                        request(
                            s,
                            "stop",
                            json!({ "id": id }),
                            Some(format!("Stopped warming “{label}”")),
                        )
                    }),
                )
        }))
}

fn panel<S: Host>(t: &Theme, warm: &WarmState, current: u64, now: f64) -> El {
    let failed = warm.last.as_ref().is_some_and(|last| last.error.is_some());
    let on = warm.on;
    let line = |words: String, ink: Color| text(words).font(type_::CODE).color(ink).wrap();
    col()
        .w_full()
        .max_h(MAX_HEIGHT)
        .scroll(ScrollSpec::default())
        .child(
            col()
                .w_full()
                .px(12.0)
                .py(12.0)
                .child(
                    row()
                        .w_full()
                        .gap(12.0)
                        .center_y()
                        .child(
                            text("Keep this context warm")
                                .font(type_::CODE)
                                .color(t.ink)
                                .grow(1.0),
                        )
                        .child(switch::view(
                            t,
                            "warm-switch".to_owned(),
                            "Keep this context warm".to_owned(),
                            on,
                            // A failure leaves the switch as it was.
                            move |s: &mut S| request(s, "set", json!({ "on": !on }), None),
                        )),
                )
                .child(el().w_full().h(1.0).mt(8.0).fill(t.edge_soft))
                .child(
                    col()
                        .w_full()
                        .gap(4.0)
                        .pt(8.0)
                        .child(line(cache_line(warm, now), t.muted))
                        .child(line(next_line(warm, now), t.faint))
                        .children(warm.last.as_ref().map(|last| {
                            let what = match &last.error {
                                Some(error) => format!(": {error}"),
                                None => format!(
                                    " · read {}, wrote {}",
                                    tokens(last.read.unwrap_or(0.0)),
                                    tokens(last.write.unwrap_or(0.0))
                                ),
                            };
                            line(
                                format!("Last ping {}{what}", ago(last.at, now)),
                                if failed { t.danger } else { t.faint },
                            )
                        }))
                        .child(
                            line(
                                "One small request 55 min after the last, until you have been away 8 h."
                                    .to_owned(),
                                t.faint,
                            )
                            .pt(4.0),
                        ),
                )
                .children((!warm.sessions.is_empty()).then(|| warming::<S>(t, &warm.sessions, current))),
        )
}

fn view<S: Host>(s: &S, layer: &mut Vec<El>) -> Option<El> {
    let current = s.session()?;
    let held = s.store().get::<Warm>()?;
    let warm = held.warm.as_ref()?;
    let t = s.theme();
    let now = s.now();
    let ink = if warm.on { t.ember } else { t.faint.alpha(0.6) };
    let chip = row()
        .key("warm")
        .role("button")
        .label("Keep warm")
        .help(held.help.as_ref().map_or_else(
            || format!("Keep warm: {}", cache_line(warm, now).to_lowercase()),
            |(_, help)| help.clone(),
        ))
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
            let held = s.store_mut().get_mut::<Warm>();
            held.open = !held.open;
        })
        .child(icon(&FLAME, 14.0).color(ink))
        .child(text("warm").font(type_::CODE).color(ink));
    let popover = Popover::new("warm-popover")
        .label("Keep warm")
        .trigger(chip)
        .open(held.open)
        .placement(Placement::Top)
        .width(WIDTH)
        .padding(0.0)
        .close_on_escape(true)
        .focus_return(true)
        .on_close(|s: &mut S| s.store_mut().get_mut::<Warm>().open = false);
    Some(
        popover::lazy(popover, held.open, || panel::<S>(t, warm, current, now))
            .build(t.kit(), layer),
    )
}

pub fn half<S: Host>() -> Half<S> {
    Half {
        status: vec![StatusItem {
            id: "warm",
            slot: "end",
            order: 0,
            view: view::<S>,
        }],
        poll: Some(poll::<S>),
        ..Half::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(on: bool, last_request: Option<f64>, next_at: Option<f64>, error: bool) -> WarmState {
        WarmState {
            on,
            last_request,
            next_at,
            last: error.then(|| Ping {
                at: 2.0,
                read: None,
                write: None,
                error: Some("x".to_owned()),
            }),
            sessions: Vec::new(),
        }
    }

    #[test]
    fn it_says_why_no_ping_is_coming() {
        assert_eq!(next_line(&state(false, None, None, false), 0.0), "Off");
        assert_eq!(
            next_line(&state(true, Some(1.0), None, true), 10.0),
            "Waiting for the next answer"
        );
        assert_eq!(
            next_line(&state(true, Some(0.0), None, false), TTL),
            "Cache is cold"
        );
        assert_eq!(
            next_line(&state(true, Some(0.0), None, false), 10.0),
            "Stopped: no input from you for 8 h"
        );
        assert_eq!(
            cache_line(&state(true, None, None, false), 0.0),
            "No request on the cache yet"
        );
    }
}
