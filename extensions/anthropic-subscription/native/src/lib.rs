//! The native half of `details.tsx` and `web/account-details.tsx`: the Extensions dialog's page, with the live
//! billing diagnostics, read every three seconds while it is open, and the account check made on a click.

use pi_durable_agent_native_sdk::format::moment;
use pi_durable_agent_native_sdk::rune::{El, Latest, Tx, col, row, text};
use pi_durable_agent_native_sdk::rune_kit::{ButtonVariant, Checkbox};
use pi_durable_agent_native_sdk::serde_json::{self, Value, json};
use pi_durable_agent_native_sdk::text_button::plain;
use pi_durable_agent_native_sdk::theme::{Theme, text as type_};
use pi_durable_agent_native_sdk::{Actions, DetailsCx, Half, Host, alert};
use serde::Deserialize;

const FOLDER: &str = "anthropic-subscription";
/// `refs.ts`'s `DEFAULT_VERSION`.
const DEFAULT_VERSION: &str = "2.1.326";
const REFRESH_S: f64 = 3.0;

#[derive(Clone, Debug, Deserialize)]
struct VersionError {
    hint: String,
}

#[derive(Clone, Debug, Deserialize)]
struct Last {
    outcome: String,
    provider: String,
    at: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Diagnostics {
    version: String,
    sent_version: Option<String>,
    source: String,
    learned_floor: Option<String>,
    last_retry: String,
    transport_version: Option<String>,
    version_error: Option<VersionError>,
    last: Option<Last>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Profile {
    organization_type: Option<String>,
    subscription_status: Option<String>,
    rate_limit_tier: Option<String>,
    seat_tier: Option<String>,
    extra_usage_enabled: Option<bool>,
    email: Option<String>,
    organization_name: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
enum Account {
    NotOauth,
    Unavailable {
        reason: String,
    },
    #[serde(rename_all = "camelCase")]
    Profile {
        checked_at: f64,
        profile: Profile,
    },
}

#[derive(Default)]
struct Page {
    /// The page is on screen: leaving it drops what it read, as web's page unmounting does.
    open: bool,
    diagnostics: Option<Diagnostics>,
    error: Option<String>,
    reads: Latest<Result<Diagnostics, String>>,
    next_read: f64,
    include_identity: bool,
    account: Option<Account>,
    checking: bool,
    failed: bool,
    checks: Latest<Result<Account, String>>,
}

fn call<T: for<'de> Deserialize<'de>>(
    actions: &Actions,
    name: &str,
    args: &Value,
) -> Result<T, String> {
    let answer = actions.call(FOLDER, name, None, args)?;
    serde_json::from_value(answer).map_err(|_| format!("Invalid {name}"))
}

fn poll<S: Host>(s: &mut S, tx: &mut Tx) -> bool {
    let showing = s.details_open() == Some(FOLDER);
    let now = tx.clock();
    let (actions, waker) = (s.actions(), s.waker());
    let held = s.store_mut().get_mut::<Page>();
    if !showing {
        if held.open {
            *held = Page::default();
            return true;
        }
        return false;
    }
    if let Some(waker) = waker {
        held.reads.set_waker(waker.clone());
        held.checks.set_waker(waker);
    }
    held.open = true;
    let mut changed = false;
    if now >= held.next_read {
        held.next_read = f64::INFINITY;
        held.reads.request(actions, |actions| {
            call(&actions, "diagnostics", &Value::Null)
        });
    }
    if let Some(answer) = held.reads.take() {
        match answer {
            Ok(found) => {
                held.diagnostics = Some(found);
                held.error = None;
            }
            Err(error) => held.error = Some(error),
        }
        held.next_read = now + REFRESH_S;
        changed = true;
    }
    if let Some(answer) = held.checks.take() {
        held.checking = false;
        match answer {
            Ok(account) => held.account = Some(account),
            Err(_) => held.failed = true,
        }
        changed = true;
    }
    if held.next_read.is_finite() {
        tx.wake_at(held.next_read);
    }
    changed
}

fn check<S: Host>(s: &mut S) {
    let actions = s.actions();
    let held = s.store_mut().get_mut::<Page>();
    if held.checking {
        return;
    }
    held.checking = true;
    held.failed = false;
    held.account = None;
    let include = held.include_identity;
    held.checks.request(actions, move |actions| {
        call(&actions, "account", &json!({ "includeIdentity": include }))
    });
}

/// One line of a `<dl>`: the term on the left, faint, and its value on the right.
fn pair(t: &Theme, term: &str, value: String, mono: bool, ink: bool) -> El {
    row()
        .w_full()
        .gap(16.0)
        .child(text(term.to_owned()).font(type_::META).color(t.faint))
        .child(
            text(value)
                .font(if mono { type_::CODE } else { type_::META })
                .color(if ink { t.ink } else { t.muted })
                .wrap_anywhere()
                .align(pi_durable_agent_native_sdk::rune::Align::End)
                .grow(1.0)
                .min_w(0.0),
        )
}

fn diagnostics(t: &Theme, state: &Diagnostics) -> El {
    let source = match state.source.as_str() {
        "default" => "Default",
        "environment" => "Environment variable",
        "transport" => "Pi transport",
        _ => "Required by Anthropic",
    };
    let retry = match state.last_retry.as_str() {
        "none" => "Not attempted",
        "recovered" => "Recovered",
        _ => "Failed",
    };
    let last = state
        .last
        .as_ref()
        .map_or("No requests yet", |last| match last.outcome.as_str() {
            "applied" => "Shaping applied",
            "not-oauth" => "Skipped: not an OAuth request",
            "already-shaped" => "Skipped: billing block already present",
            _ => "Skipped: no first-user text",
        });
    let or =
        |value: &Option<String>, missing: &str| value.clone().unwrap_or_else(|| missing.to_owned());
    col()
        .w_full()
        .gap(6.0)
        .child(pair(
            t,
            "Selected billing version",
            state.version.clone(),
            true,
            true,
        ))
        .child(pair(
            t,
            "Sent billing version",
            or(&state.sent_version, "Not observed / unavailable"),
            true,
            true,
        ))
        .child(pair(t, "Selection source", source.to_owned(), false, false))
        .child(pair(
            t,
            "Pi User-Agent version",
            or(&state.transport_version, "Not observed yet"),
            true,
            false,
        ))
        .child(pair(
            t,
            "Learned minimum",
            or(&state.learned_floor, "None"),
            true,
            false,
        ))
        .child(pair(t, "Version retry", retry.to_owned(), false, false))
        .child(pair(
            t,
            "Last Anthropic request",
            last.to_owned(),
            false,
            false,
        ))
        .children(state.last.as_ref().map(|last| {
            col()
                .w_full()
                .gap(6.0)
                .child(pair(t, "Provider", last.provider.clone(), false, false))
                .child(pair(t, "Time", moment(last.at), false, false))
        }))
}

fn account<S: Host>(t: &Theme, held: &Page) -> El {
    let include = held.include_identity;
    let checking = held.checking;
    let label = if checking {
        "Checking…"
    } else {
        "Check subscription"
    };
    let button = plain(label, ButtonVariant::GhostMuted)
        .disabled(checking)
        .on_press(|s: &mut S| check(s))
        .build(t.kit())
        .border(1.0, t.edge_soft);
    let checkbox = Checkbox::new(include)
        .label("Include email and organization")
        .aria_disabled(checking)
        .on_toggle(move |s: &mut S| {
            let held = s.store_mut().get_mut::<Page>();
            if !held.checking {
                held.include_identity = !include;
                held.account = None;
            }
        })
        .build(t.kit());
    let unknown = |value: &Option<String>| value.clone().unwrap_or_else(|| "Unknown".to_owned());
    let result = held.account.as_ref().map(|account| match account {
        Account::NotOauth => text("No Anthropic OAuth authorization configured.")
            .font(type_::META)
            .color(t.muted),
        Account::Unavailable { reason } => {
            alert::warn(t, &format!("Account unavailable: {reason}"))
        }
        Account::Profile {
            checked_at,
            profile,
        } => col()
            .w_full()
            .gap(6.0)
            .child(pair(
                t,
                "Subscription type",
                unknown(&profile.organization_type),
                false,
                false,
            ))
            .child(pair(
                t,
                "Subscription status",
                unknown(&profile.subscription_status),
                false,
                false,
            ))
            .child(pair(
                t,
                "Extra usage",
                match profile.extra_usage_enabled {
                    None => "Unknown",
                    Some(true) => "Enabled",
                    Some(false) => "Disabled",
                }
                .to_owned(),
                false,
                false,
            ))
            .child(pair(
                t,
                "Rate limit tier",
                unknown(&profile.rate_limit_tier),
                false,
                false,
            ))
            .child(pair(
                t,
                "Seat tier",
                unknown(&profile.seat_tier),
                false,
                false,
            ))
            .children(include.then(|| {
                col()
                    .w_full()
                    .gap(6.0)
                    .child(pair(t, "Email", unknown(&profile.email), false, false))
                    .child(pair(
                        t,
                        "Organization",
                        unknown(&profile.organization_name),
                        false,
                        false,
                    ))
            }))
            .child(pair(t, "Checked", moment(*checked_at), false, false)),
    });
    col()
        .key("anthropic-account")
        .w_full()
        .gap(8.0)
        .mt(4.0)
        .pt(12.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.edge_soft)
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(text("Subscription account").font(type_::META).color(t.ink))
                .child(button),
        )
        .child(checkbox)
        .children(held.failed.then(|| alert::view(t, "Could not check the account. Please try again.")))
        .children(result)
        .child(
            text("Queried only on click via an undocumented Anthropic endpoint. Account status does not confirm how a model request was billed.")
                .font(type_::META)
                .color(t.faint)
                .wrap(),
        )
}

fn details<S: Host>(s: &S, cx: &DetailsCx) -> El {
    let t = s.theme();
    let empty = Page::default();
    let held = s.store().get::<Page>().unwrap_or(&empty);
    let faint = |words: &str| {
        text(words.to_owned())
            .font(type_::META)
            .color(t.faint)
            .wrap()
    };
    let mut page = col().w_full().gap(12.0);
    if cx.enabled && cx.installed {
        page = page
            .children(held.error.as_deref().map(|error| alert::view(t, error)))
            .child(match &held.diagnostics {
                None => faint(if held.error.is_none() {
                    "Loading diagnostics…"
                } else {
                    "Diagnostics unavailable."
                }),
                Some(state) => diagnostics(t, state),
            })
            .children(
                held.diagnostics
                    .as_ref()
                    .and_then(|state| state.version_error.as_ref())
                    .map(|error| alert::warn(t, &error.hint)),
            )
            .child(account::<S>(t, held))
            .children(
                (held.error.is_some() && held.diagnostics.is_some())
                    .then(|| faint("Values above are from the last successful refresh.")),
            );
    } else {
        page = page
            .child(
                text(format!(
                    "{} Live diagnostics unavailable.",
                    if cx.enabled {
                        "Extension not installed."
                    } else {
                        "Extension disabled."
                    }
                ))
                .font(type_::META)
                .color(t.muted)
                .wrap(),
            )
            .child(faint(&format!(
                "Bundled default: {DEFAULT_VERSION}. The configured version is available only while enabled."
            )));
    }
    page.child(faint(
        "Selected version follows the default, Pi User-Agent and learned minimum unless overridden. Sent version is read from the outgoing billing block; existing blocks are left unchanged. Diagnostics show the latest Anthropic messages request across sessions and reset on reload or disable.",
    ))
    .child(faint(
        "Shaping does not confirm that a request was charged to subscription limits.",
    ))
}

pub fn half<S: Host>() -> Half<S> {
    Half {
        details: Some(details::<S>),
        poll: Some(poll::<S>),
        ..Half::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_account_answers_parse() {
        let parse = |value: Value| serde_json::from_value::<Account>(value).ok();
        assert!(matches!(
            parse(json!({ "kind": "not-oauth" })),
            Some(Account::NotOauth)
        ));
        assert!(matches!(
            parse(json!({ "kind": "unavailable", "reason": "401" })),
            Some(Account::Unavailable { .. })
        ));
        let profile = json!({
            "kind": "profile",
            "checkedAt": 1.0,
            "profile": {
                "organizationType": "max", "subscriptionStatus": null, "rateLimitTier": null,
                "seatTier": null, "extraUsageEnabled": true, "email": null, "organizationName": null
            }
        });
        assert!(matches!(parse(profile), Some(Account::Profile { .. })));
        assert!(parse(json!({ "kind": "other" })).is_none());
    }

    #[test]
    fn the_server_s_diagnostics_parse() {
        // What a server answered, sent version and version error both absent.
        let answer = json!({
            "version": "2.1.326", "sentVersion": null, "source": "default", "transportVersion": "2.1.322",
            "learnedFloor": null, "lastRetry": "none", "versionError": null,
            "last": { "outcome": "no-user-text", "provider": "anthropic", "at": 1797802108168.0 }
        });
        let found: Diagnostics = serde_json::from_value(answer).unwrap();
        assert_eq!(found.transport_version.as_deref(), Some("2.1.322"));
        assert_eq!(
            found.last.map(|last| last.outcome),
            Some("no-user-text".to_owned())
        );
    }
}
