//! The native half of `web.tsx` and `details.tsx`: Generate name in a session's menu, and the Extensions dialog's
//! page with the switch that names a session when its run ends.

use pi_durable_agent_native_sdk::rune::{El, Icon, Latest, Tx, col, row, text};
use pi_durable_agent_native_sdk::serde_json::{Value, json};
use pi_durable_agent_native_sdk::theme::text as type_;
use pi_durable_agent_native_sdk::{Actions, DetailsCx, Half, Host, SessionMenuItem, alert, switch};

const FOLDER: &str = "auto-session-name";

/// Lucide's `sparkles`, as `lucide-react` 1.88.0 ships it (ISC, `LICENSE.lucide`).
static SPARKLES: Icon = Icon {
    name: "lucide-sparkles",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M11.017 2.814a1 1 0 0 1 1.966 0l1.051 5.558a2 2 0 0 0 1.594 1.594l5.558 1.051a1 1 0 0 1 0 1.966l-5.558 1.051a2 2 0 0 0-1.594 1.594l-1.051 5.558a1 1 0 0 1-1.966 0l-1.051-5.558a2 2 0 0 0-1.594-1.594l-5.558-1.051a1 1 0 0 1 0-1.966l5.558-1.051a2 2 0 0 0 1.594-1.594z"/><path d="M20 2v4"/><path d="M22 4h-4"/><circle cx="4" cy="20" r="2"/></g>"#,
};

#[derive(Default)]
struct Names {
    /// A menu's Generate name: only its failure is said.
    runs: Latest<Result<(), String>>,
    /// The details page's: whether a settled run names its session, read each time the page opens.
    asked: bool,
    auto: Option<bool>,
    error: Option<String>,
    saving: bool,
    settings: Latest<Result<bool, String>>,
}

fn auto(actions: &Actions, name: &str, args: &Value) -> Result<bool, String> {
    actions
        .call(FOLDER, name, None, args)?
        .get("auto")
        .and_then(Value::as_bool)
        .ok_or_else(|| "Invalid auto-name settings".to_owned())
}

fn poll<S: Host>(s: &mut S, tx: &mut Tx) -> bool {
    let showing = s.details_open() == Some(FOLDER);
    let (actions, waker) = (s.actions(), s.waker());
    let held = s.store_mut().get_mut::<Names>();
    if let Some(waker) = waker {
        held.runs.set_waker(waker.clone());
        held.settings.set_waker(waker);
    }
    let mut changed = false;
    if showing && !held.asked {
        held.asked = true;
        held.settings
            .request(actions, |actions| auto(&actions, "settings", &Value::Null));
    } else if !showing && held.asked {
        held.asked = false;
        held.auto = None;
        held.error = None;
        changed = true;
    }
    if let Some(answer) = held.settings.take()
        && held.asked
    {
        held.saving = false;
        match answer {
            Ok(found) => {
                held.auto = Some(found);
                held.error = None;
            }
            Err(error) => held.error = Some(error),
        }
        changed = true;
    }
    if let Some(Err(error)) = held.runs.take() {
        s.notify(tx, error);
        changed = true;
    }
    changed
}

fn generate<S: Host>(s: &mut S, _: &mut Tx, session: u64) {
    let actions = s.actions();
    s.store_mut()
        .get_mut::<Names>()
        .runs
        .request(actions, move |actions| {
            actions
                .call(FOLDER, "generate", Some(session), &Value::Null)
                .map(drop)
        });
}

fn details<S: Host>(s: &S, cx: &DetailsCx) -> El {
    let t = s.theme();
    if !(cx.enabled && cx.installed) {
        return text("Turn the extension on to name sessions.")
            .font(type_::META)
            .color(t.muted);
    }
    let held = s.store().get::<Names>();
    let on = held.and_then(|held| held.auto).unwrap_or(false);
    col()
        .w_full()
        .gap(12.0)
        .children(
            held.and_then(|held| held.error.as_deref())
                .map(|error| alert::view(t, error)),
        )
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(
                    text("Name a session when its run ends")
                        .font(type_::META)
                        .color(t.ink),
                )
                .child(switch::view(
                    t,
                    "auto-name-switch".to_owned(),
                    "Name a session when its run ends".to_owned(),
                    on,
                    move |s: &mut S| {
                        let actions = s.actions();
                        let held = s.store_mut().get_mut::<Names>();
                        if held.auto.is_none() || held.saving {
                            return;
                        }
                        held.saving = true;
                        held.settings.request(actions, move |actions| {
                            auto(&actions, "setAuto", &json!({ "auto": !on }))
                        });
                    },
                )),
        )
        .child(
            text("Off by default, so a session keeps the name its first question gives it. A name set by hand is never replaced. The menu on a session row names it either way.")
                .font(type_::META)
                .color(t.faint)
                .wrap(),
        )
}

pub fn half<S: Host>() -> Half<S> {
    Half {
        session_menu: vec![SessionMenuItem {
            id: "generate-name",
            label: |_| "Generate name".to_owned(),
            icon: |_| &SPARKLES,
            run: generate::<S>,
            submenu: None,
        }],
        details: Some(details::<S>),
        poll: Some(poll::<S>),
        ..Half::default()
    }
}
