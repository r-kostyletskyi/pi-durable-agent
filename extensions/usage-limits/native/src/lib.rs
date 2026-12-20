//! The native half of `web.tsx` and `web/resets-dialog.tsx`: the open session's provider limit in the status bar,
//! every provider's limits in its popover, and an Anthropic limit reset spent after a second question.

use pi_durable_agent_native_sdk::format::day;
use pi_durable_agent_native_sdk::rune::{
    Color, El, Icon, Latest, ScrollSpec, Tx, col, icon, row, text,
};
use pi_durable_agent_native_sdk::rune_kit::{ButtonVariant, Dialog, Placement, Popover, Spinner};
use pi_durable_agent_native_sdk::serde_json::{self, Value, json};
use pi_durable_agent_native_sdk::text_button::{answer, plain, primary};
use pi_durable_agent_native_sdk::theme::{Theme, text as type_, text::medium};
use pi_durable_agent_native_sdk::{
    Actions, DetailsCx, Half, Host, StatusItem, alert, icon_button, progress, switch,
};
use serde::Deserialize;

/// Lucide's `gauge` and `refresh-cw`, as `lucide-react` 1.88.0 ships them (ISC, `LICENSE.lucide`).
static GAUGE: Icon = Icon {
    name: "lucide-gauge",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="m12 14 4-4"/><path d="M3.34 19a10 10 0 1 1 17.32 0"/></g>"#,
};
static REFRESH: Icon = Icon {
    name: "lucide-refresh-cw",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"/><path d="M8 16H3v5"/></g>"#,
};

const REFRESH_S: f64 = 5.0 * 60.0;
const WARN_ABOVE: f64 = 70.0;
const DANGER_ABOVE: f64 = 90.0;
/// Web's `w-72`, and what a meter has inside its provider's card (`p-3`, the card's `p-2` and border).
const WIDTH: f32 = 288.0;
const METER: f32 = WIDTH - 24.0 - 16.0 - 2.0;
/// shortcut: web caps the popover at 70% of the window's height; a half is not told the window's size, so this
/// is 70% of a 720-point window. Upgrade when `Host` says the window's size.
const MAX_HEIGHT: f32 = 504.0;
/// Web's `sm:max-w-md`.
const DIALOG: f32 = 448.0;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Bucket {
    label: String,
    /// The five-hour session window: the one the status bar shows.
    session: bool,
    pct: f64,
    resets_at: Option<f64>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Grant {
    id: String,
    label: String,
    left: u64,
    total: u64,
    ends_at: Option<f64>,
    usable: bool,
    reason: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
struct Provider {
    id: String,
    name: String,
    buckets: Vec<Bucket>,
    resets: Option<Vec<Grant>>,
    error: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
struct UsageResult {
    providers: Vec<Provider>,
    at: f64,
}

#[derive(Default)]
struct Usage {
    data: Option<UsageResult>,
    loading: bool,
    failure: Option<String>,
    reads: Latest<Result<UsageResult, String>>,
    next_read: f64,
    open: bool,
    /// The provider whose resets are listed; the dialog lives outside the popover, which closes.
    resets_of: Option<String>,
    /// The grant the second question is about.
    asking: Option<Grant>,
    spending: bool,
    spend_failure: Option<String>,
    spends: Latest<Result<(), String>>,
    /// The details page's: the providers hidden, read each time the page opens.
    hidden: Option<Vec<String>>,
    settings_asked: bool,
    settings_error: Option<String>,
    saving: bool,
    settings: Latest<(bool, Result<Vec<String>, String>)>,
}

/// `refs.ts`'s `PROVIDERS`: what the details page offers to show or hide.
const PROVIDERS: [(&str, &str); 4] = [
    ("anthropic", "Anthropic"),
    ("opencode-go", "OpenCode Go"),
    ("codex", "OpenAI Codex"),
    ("kiro", "Kiro"),
];

#[derive(Deserialize)]
struct Settings {
    hidden: Vec<String>,
}

fn settings(actions: &Actions, name: &str, args: &Value) -> Result<Vec<String>, String> {
    let answer = actions.call("usage-limits", name, None, args)?;
    serde_json::from_value::<Settings>(answer)
        .map(|found| found.hidden)
        .map_err(|_| "Invalid usage settings".to_owned())
}

/// Pi's provider id, from the session's `provider/id` model, to the reader that serves it.
fn reader_for(model: Option<&str>) -> Option<&'static str> {
    match model?.split('/').next()? {
        "anthropic" => Some("anthropic"),
        "opencode-go" => Some("opencode-go"),
        "openai" | "openai-codex" => Some("codex"),
        "kiro-acp" => Some("kiro"),
        _ => None,
    }
}

fn tone(t: &Theme, pct: f64) -> Color {
    if pct > DANGER_ABOVE {
        t.danger
    } else if pct > WARN_ABOVE {
        t.warn
    } else {
        t.accent
    }
}

/// "resets in 2d 3h", as the terminal's `/usage` says it.
fn until(resets_at: Option<f64>, now: f64) -> String {
    let Some(resets_at) = resets_at else {
        return String::new();
    };
    let minutes = ((resets_at - now) / 60_000.0).round().max(0.0) as u64;
    let (days, hours) = (minutes / 1440, minutes % 1440 / 60);
    let mut parts = Vec::new();
    if days > 0 {
        parts.push(format!("{days}d"));
    }
    if hours > 0 {
        parts.push(format!("{hours}h"));
    }
    if days == 0 {
        parts.push(format!("{}m", minutes % 60));
    }
    format!("resets in {}", parts.join(" "))
}

/// The status bar is narrow: long window labels shrink there; the popover keeps them whole.
fn short(label: &str) -> &str {
    match label {
        "5 hours" => "5h",
        "Credits" => "Cred.",
        other => other,
    }
}

fn read(actions: Actions, held: &mut Usage, fresh: bool) {
    held.loading = fresh;
    held.next_read = f64::INFINITY;
    held.reads.request(actions, move |actions| {
        let args = if fresh {
            json!({ "fresh": true })
        } else {
            Value::Null
        };
        let answer = actions.call("usage-limits", "providers", None, &args)?;
        serde_json::from_value(answer).map_err(|_| "Invalid usage result".to_owned())
    });
}

/// Asks every provider again, past the server's cache: the popover opening, the refresh button, a spent reset.
fn refresh<S: Host>(s: &mut S) {
    let actions = s.actions();
    read(actions, s.store_mut().get_mut::<Usage>(), true);
}

fn poll<S: Host>(s: &mut S, tx: &mut Tx) -> bool {
    let now = tx.clock();
    let (actions, waker) = (s.actions(), s.waker());
    let showing = s.details_open() == Some("usage-limits");
    let held = s.store_mut().get_mut::<Usage>();
    if let Some(waker) = waker {
        held.reads.set_waker(waker.clone());
        held.settings.set_waker(waker.clone());
        held.spends.set_waker(waker);
    }
    if showing && !held.settings_asked {
        held.settings_asked = true;
        held.settings.request(actions.clone(), |actions| {
            (false, settings(&actions, "settings", &Value::Null))
        });
    } else if !showing && held.settings_asked {
        held.settings_asked = false;
        held.hidden = None;
        held.settings_error = None;
    }
    if now >= held.next_read {
        read(actions.clone(), held, false);
    }
    let mut changed = false;
    if let Some(answer) = held.reads.take() {
        match answer {
            Ok(found) => {
                held.data = Some(found);
                held.failure = None;
            }
            Err(error) => held.failure = Some(error),
        }
        held.loading = false;
        held.next_read = now + REFRESH_S;
        changed = true;
    }
    if let Some((saved, answer)) = held.settings.take()
        && held.settings_asked
    {
        held.saving = false;
        match answer {
            Ok(hidden) => {
                held.hidden = Some(hidden);
                held.settings_error = None;
                // What the server asks changed: read the limits again at once.
                if saved {
                    read(actions.clone(), held, true);
                }
            }
            Err(error) => held.settings_error = Some(error),
        }
        changed = true;
    }
    if let Some(answer) = held.spends.take() {
        held.spending = false;
        match answer {
            Ok(()) => held.asking = None,
            Err(error) => held.spend_failure = Some(error),
        }
        // A failed claim may still have gone through: read again either way.
        read(actions, held, true);
        changed = true;
    }
    if held.next_read.is_finite() {
        tx.wake_at(held.next_read);
    }
    changed
}

fn bucket_row(t: &Theme, provider: &str, bucket: &Bucket, now: f64) -> El {
    let reset = until(bucket.resets_at, now);
    col()
        .key(format!("usage/{provider}/{}", bucket.label))
        .w_full()
        .pb(8.0)
        .child(
            row()
                .w_full()
                .child(
                    text(bucket.label.clone())
                        .font(type_::META)
                        .color(t.muted)
                        .grow(1.0),
                )
                .child(
                    text(format!("{}%", bucket.pct.round()))
                        .font(type_::CODE)
                        .color(t.ink),
                ),
        )
        .child(
            progress::view(t, bucket.pct / 100.0, tone(t, bucket.pct), METER)
                .h(6.0)
                .my(4.0),
        )
        .children((!reset.is_empty()).then(|| text(reset).font(type_::META).color(t.faint)))
}

fn provider_card<S: Host>(t: &Theme, provider: &Provider, reader: Option<&str>, now: f64) -> El {
    let resets = provider.resets.as_ref().map(|grants| {
        let left: u64 = grants.iter().map(|grant| grant.left).sum();
        let id = provider.id.clone();
        let line = text(format!("Limit resets: {left}"))
            .font(type_::META)
            .color(if left == 0 { t.faint } else { t.accent })
            .mt(4.0);
        if left == 0 {
            line
        } else {
            line.role("button")
                .focusable(true)
                .keyboard_focus_only()
                .press_on_return()
                .on_press(move |s: &mut S, _: &mut Tx| {
                    let held = s.store_mut().get_mut::<Usage>();
                    held.open = false;
                    held.resets_of = Some(id.clone());
                })
        }
    });
    col()
        .key(format!("usage/{}", provider.id))
        .w_full()
        .px(8.0)
        .py(8.0)
        .border(
            1.0,
            if reader == Some(provider.id.as_str()) {
                t.accent
            } else {
                t.edge_soft
            },
        )
        .child(
            text(provider.name.clone())
                .font(medium(type_::META))
                .color(t.ink)
                .pb(6.0),
        )
        .children(provider.error.as_deref().map(|error| alert::view(t, error)))
        .children(
            provider
                .buckets
                .iter()
                .map(|bucket| bucket_row(t, &provider.id, bucket, now)),
        )
        .children(resets)
}

fn panel<S: Host>(t: &Theme, held: &Usage, reader: Option<&str>) -> El {
    let refresh_button = if held.loading {
        Spinner::new().size(14.0).color(t.muted).build(t.kit())
    } else {
        icon_button::view(
            t,
            "usage-refresh",
            "Refresh",
            &REFRESH,
            icon_button::ICON_SM,
            None,
        )
        .on_press(|s: &mut S, _: &mut Tx| refresh(s))
    };
    let now = held.data.as_ref().map_or(0.0, |data| data.at);
    col()
        .w_full()
        .max_h(MAX_HEIGHT)
        .scroll(ScrollSpec::default())
        .child(
            col()
                .w_full()
                .px(12.0)
                .py(12.0)
                .gap(12.0)
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .child(
                            text("Provider usage")
                                .font(medium(type_::META))
                                .color(t.ink)
                                .grow(1.0),
                        )
                        .child(refresh_button),
                )
                .children(
                    held.failure
                        .as_deref()
                        .map(|failure| alert::view(t, failure)),
                )
                .children(
                    held.data
                        .as_ref()
                        .filter(|data| data.providers.is_empty())
                        .map(|_| {
                            text("No signed-in provider reports limits.")
                                .font(type_::META)
                                .color(t.faint)
                        }),
                )
                .children(held.data.iter().flat_map(|data| {
                    data.providers
                        .iter()
                        .map(|provider| provider_card::<S>(t, provider, reader, now))
                }))
                .children(
                    (held.data.is_none() && held.failure.is_none())
                        .then(|| Spinner::new().size(14.0).color(t.faint).build(t.kit())),
                ),
        )
}

fn describe(grant: &Grant) -> String {
    let mut parts = vec![format!("{} of {} left", grant.left, grant.total)];
    if let Some(ends_at) = grant.ends_at {
        parts.push(format!("use by {}", day(ends_at)));
    }
    if grant.left > 0 && !grant.usable {
        parts.push(
            grant
                .reason
                .clone()
                .unwrap_or_else(|| "not usable now".to_owned()),
        );
    }
    parts.join(" · ")
}

/// A provider's limit-reset grants, unused first; one is spent only after a second question.
fn resets<S: Host>(s: &S, layer: &mut Vec<El>) {
    let Some(held) = s.store().get::<Usage>() else {
        return;
    };
    let t = s.theme();
    let Some(grants) = held.resets_of.as_ref().and_then(|id| {
        held.data
            .as_ref()?
            .providers
            .iter()
            .find(|provider| &provider.id == id)?
            .resets
            .as_ref()
    }) else {
        return;
    };
    // The spent ones stay below the rest, as a record.
    let mut sorted: Vec<&Grant> = grants.iter().collect();
    sorted.sort_by_key(|grant| grant.left == 0);
    let rows = col()
        .w_full()
        .px(4.0)
        .py(4.0)
        .children(sorted.into_iter().map(|grant| {
            let use_button = (grant.left > 0).then(|| {
                let asked = grant.clone();
                let button = primary(t, "Use").disabled(!grant.usable);
                button
                    .on_press(move |s: &mut S| {
                        let held = s.store_mut().get_mut::<Usage>();
                        held.spend_failure = None;
                        held.asking = Some(asked.clone());
                    })
                    .build(t.kit())
            });
            row()
                .key(format!("usage-grant/{}", grant.id))
                .w_full()
                .px(8.0)
                .py(8.0)
                .gap(8.0)
                .center_y()
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .child(
                            text(grant.label.clone())
                                .font(type_::UI)
                                .color(if grant.left == 0 { t.faint } else { t.ink })
                                .wrap(),
                        )
                        .child(
                            text(describe(grant))
                                .font(type_::META)
                                .color(t.faint)
                                .wrap(),
                        ),
                )
                .children(use_button)
        }));
    Dialog::new("usage-resets", "Limit resets")
        .open(held.asking.is_none())
        .description("A reset refills the limits it names at once.")
        .width(DIALOG)
        .fit()
        .child(rows)
        .on_close(|s: &mut S| s.store_mut().get_mut::<Usage>().resets_of = None)
        .build(t.kit(), layer);
    let Some(asking) = &held.asking else {
        return;
    };
    let spending = held.spending;
    let sure = if spending { "Using…" } else { "Yes, use it" };
    let id = asking.id.clone();
    let yes = answer(primary(t, sure), sure, true)
        .disabled(spending)
        .on_press(move |s: &mut S| {
            let actions = s.actions();
            let held = s.store_mut().get_mut::<Usage>();
            held.spending = true;
            held.spend_failure = None;
            let id = id.clone();
            held.spends.request(actions, move |actions| {
                actions
                    .call("usage-limits", "spendReset", None, &json!({ "id": id }))
                    .map(drop)
            });
        })
        .build(t.kit())
        .key("usage-spend-yes");
    let no = answer(plain("No", ButtonVariant::GhostMuted), "No", false)
        .disabled(spending)
        .on_press(|s: &mut S| close_question(s))
        .build(t.kit())
        .key("usage-spend-no");
    let words = format!(
        "{}. It refills your limits now and cannot be undone.",
        asking.label
    );
    let header = col()
        .w_full()
        .gap(2.0)
        .px(12.0)
        .py(10.0)
        .child(
            text("Use this reset?")
                .font(medium(type_::INTERFACE))
                .color(t.ink),
        )
        .child(text(words.clone()).font(type_::META).color(t.muted).wrap());
    Dialog::alert("usage-spend", "Use this reset?")
        .open(true)
        .header(false)
        .description(words)
        .width(DIALOG)
        .fit()
        .child(
            col().w_full().child(header).children(
                held.spend_failure
                    .as_deref()
                    .map(|failure| alert::view(t, failure).mx(12.0).mb(4.0)),
            ),
        )
        .footer(row().gap(8.0).child(no).child(yes))
        .on_close(|s: &mut S| close_question(s))
        .build(t.kit(), layer);
}

fn close_question<S: Host>(s: &mut S) {
    let held = s.store_mut().get_mut::<Usage>();
    if !held.spending {
        held.asking = None;
    }
}

fn view<S: Host>(s: &S, layer: &mut Vec<El>) -> Option<El> {
    s.session()?;
    let held = s.store().get::<Usage>()?;
    let t = s.theme();
    let reader = reader_for(s.model());
    let provider = held.data.as_ref().and_then(|data| {
        data.providers
            .iter()
            .find(|each| Some(each.id.as_str()) == reader)
    });
    let bucket = provider.and_then(|provider| provider.buckets.iter().find(|each| each.session));
    let now = held.data.as_ref().map_or(0.0, |data| data.at);
    let title = match (provider, bucket) {
        (Some(provider), Some(bucket)) => format!(
            "{}: {}% used ({}). {}",
            provider.name,
            bucket.pct.round(),
            bucket.label,
            until(bucket.resets_at, now)
        ),
        _ => "Provider usage".to_owned(),
    };
    let mut chip = row()
        .key("usage")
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
        // Opening asks the provider again, and only opening: a phone that closes a popup has spent nothing.
        .on_press(|s: &mut S, _: &mut Tx| {
            let held = s.store_mut().get_mut::<Usage>();
            held.open = !held.open;
            if held.open {
                refresh(s);
            }
        });
    chip = match bucket {
        None => chip.child(icon(&GAUGE, 14.0).color(t.faint)),
        Some(bucket) => chip
            .child(
                text(short(&bucket.label).to_owned())
                    .font(type_::CODE)
                    .color(t.faint),
            )
            .child(progress::view(
                t,
                bucket.pct / 100.0,
                tone(t, bucket.pct),
                36.0,
            ))
            .child(
                text(format!("{}%", bucket.pct.round()))
                    .font(type_::CODE)
                    .color(t.faint),
            ),
    };
    Some(
        Popover::new("usage-popover")
            .label("Provider usage")
            .trigger(chip)
            .open(held.open)
            .placement(Placement::Top)
            .width(WIDTH)
            .padding(0.0)
            .close_on_escape(true)
            .focus_return(true)
            .on_close(|s: &mut S| s.store_mut().get_mut::<Usage>().open = false)
            .child(panel::<S>(t, held, reader))
            .build(t.kit(), layer),
    )
}

/// `details.tsx`: which providers the status bar item and its popover show.
fn details<S: Host>(s: &S, cx: &DetailsCx) -> El {
    let t = s.theme();
    if !(cx.enabled && cx.installed) {
        return text("Turn the extension on to choose providers.")
            .font(type_::META)
            .color(t.muted);
    }
    let held = s.store().get::<Usage>();
    let hidden = held.and_then(|held| held.hidden.as_ref());
    col()
        .w_full()
        .gap(12.0)
        .children(
            held.and_then(|held| held.settings_error.as_deref())
                .map(|error| alert::view(t, error)),
        )
        .child(
            text("Providers to show. A hidden provider is not asked for its limits.")
                .font(type_::META)
                .color(t.faint)
                .wrap(),
        )
        .children(PROVIDERS.iter().map(|&(id, name)| {
            let shown = hidden.is_some_and(|hidden| !hidden.iter().any(|each| each == id));
            row()
                .key(format!("usage-details/{id}"))
                .pl(12.0)
                .gap(12.0)
                .center_y()
                .child(text(name).font(type_::META).color(t.ink).w(112.0))
                .child(switch::view(
                    t,
                    format!("usage-details/{id}/switch"),
                    name.to_owned(),
                    shown,
                    move |s: &mut S| {
                        let actions = s.actions();
                        let held = s.store_mut().get_mut::<Usage>();
                        // Nothing to change before the page has read what is hidden, or while a save runs.
                        if held.hidden.is_none() || held.saving {
                            return;
                        }
                        held.saving = true;
                        held.settings.request(actions, move |actions| {
                            let args = json!({ "id": id, "shown": !shown });
                            (true, settings(&actions, "setShown", &args))
                        });
                    },
                ))
        }))
}

pub fn half<S: Host>() -> Half<S> {
    Half {
        status: vec![StatusItem {
            id: "five-hour",
            slot: "end",
            order: 0,
            view: view::<S>,
        }],
        details: Some(details::<S>),
        overlay: Some(resets::<S>),
        poll: Some(poll::<S>),
        ..Half::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reset_is_said_in_days_hours_and_minutes_as_the_terminal_says_it() {
        let now = 0.0;
        let minute = 60_000.0;
        assert_eq!(until(None, now), "");
        assert_eq!(until(Some(5.0 * minute), now), "resets in 5m");
        assert_eq!(until(Some(125.0 * minute), now), "resets in 2h 5m");
        assert_eq!(
            until(Some((2.0 * 1440.0 + 185.0) * minute), now),
            "resets in 2d 3h"
        );
        assert_eq!(until(Some(-minute), now), "resets in 0m");
    }
}
