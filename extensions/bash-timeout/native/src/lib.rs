//! The native half of `details.tsx`: the Extensions dialog's page with one number, the longest any bash command
//! may run, saved when it is done, never per keystroke: on Return, and on leaving the box.

use pi_durable_agent_native_sdk::rune::{El, Latest, TextEdit, Tx, col, text, text_input};
use pi_durable_agent_native_sdk::rune_kit::Spinner;
use pi_durable_agent_native_sdk::serde_json::{Value, json};
use pi_durable_agent_native_sdk::theme::text as type_;
use pi_durable_agent_native_sdk::{Actions, DetailsCx, Half, Host, alert};

const FOLDER: &str = "bash-timeout";
/// `refs.ts`'s bounds.
const MIN_MINUTES: u64 = 1;
const MAX_MINUTES: u64 = 120;
/// Web's `w-[30%]` of the dialog's page.
const FIELD: f32 = 192.0;

#[derive(Default)]
struct Limit {
    asked: bool,
    /// What the server holds; `None` until it said.
    current: Option<u64>,
    typed: TextEdit,
    error: Option<String>,
    reads: Latest<Result<u64, String>>,
    /// Saves go out in order but their answers need not arrive in order: only the last may draw. The turn, the
    /// value before it, and the answer.
    saves: Latest<(u64, u64, Result<u64, String>)>,
    turn: u64,
}

fn minutes(actions: &Actions, name: &str, args: &Value) -> Result<u64, String> {
    actions
        .call(FOLDER, name, None, args)?
        .get("minutes")
        .and_then(Value::as_u64)
        .ok_or_else(|| "the limit must be { minutes: number }".to_owned())
}

fn poll<S: Host>(s: &mut S, _: &mut Tx) -> bool {
    let showing = s.details_open() == Some(FOLDER);
    let (actions, waker) = (s.actions(), s.waker());
    let held = s.store_mut().get_mut::<Limit>();
    if !showing {
        if held.asked {
            *held = Limit::default();
            return true;
        }
        return false;
    }
    if let Some(waker) = waker {
        held.reads.set_waker(waker.clone());
        held.saves.set_waker(waker);
    }
    if !held.asked {
        held.asked = true;
        held.reads.request(actions, |actions| {
            minutes(&actions, "settings", &Value::Null)
        });
    }
    let mut changed = false;
    if let Some(answer) = held.reads.take() {
        match answer {
            Ok(found) => {
                held.current = Some(found);
                held.typed = TextEdit::new(found.to_string());
            }
            Err(error) => held.error = Some(error),
        }
        changed = true;
    }
    if let Some((turn, before, answer)) = held.saves.take()
        && turn == held.turn
    {
        match answer {
            Ok(found) => {
                held.current = Some(found);
                held.typed = TextEdit::new(found.to_string());
                held.error = None;
            }
            // A refusal leaves the file as it was, so the box goes back to what the server held before it.
            Err(error) => {
                held.typed = TextEdit::new(before.to_string());
                held.error = Some(error);
            }
        }
        changed = true;
    }
    changed
}

fn commit<S: Host>(s: &mut S) {
    let actions = s.actions();
    let held = s.store_mut().get_mut::<Limit>();
    let Some(before) = held.current else {
        return;
    };
    let typed = held.typed.text.trim().to_owned();
    if typed.is_empty() {
        held.typed = TextEdit::new(before.to_string());
        return;
    }
    if typed == before.to_string() {
        return;
    }
    held.turn += 1;
    let turn = held.turn;
    // Not a number goes as `null`, as web's `Number("x")` does, and the server says what it wants.
    let value: Option<f64> = typed.parse().ok();
    held.saves.request(actions, move |actions| {
        (
            turn,
            before,
            minutes(&actions, "saveSettings", &json!({ "minutes": value })),
        )
    });
}

fn details<S: Host>(s: &S, cx: &DetailsCx) -> El {
    let t = s.theme();
    // Actions come from the server half, which is not there while the folder is off or failed.
    if !cx.enabled {
        return text("Turn Bash timeout on to change its limit.")
            .font(type_::META)
            .color(t.muted);
    }
    if !cx.installed {
        return text("Bash timeout did not load; the limit is unavailable.")
            .font(type_::META)
            .color(t.muted);
    }
    let Some(held) = s
        .store()
        .get::<Limit>()
        .filter(|held| held.current.is_some())
    else {
        return match s
            .store()
            .get::<Limit>()
            .and_then(|held| held.error.as_deref())
        {
            Some(error) => alert::view(t, error),
            None => Spinner::new().size(14.0).color(t.faint).build(t.kit()),
        };
    };
    let field = text_input(&held.typed, type_::UI)
        .key("bash-timeout-minutes")
        .label("Longest run (minutes)")
        .color(t.ink)
        .single_line()
        .w(FIELD)
        .px(10.0)
        .py(6.0)
        .border(1.0, t.edge)
        .on_edit(|s: &mut S| &mut s.store_mut().get_mut::<Limit>().typed)
        .on_submit(|s: &mut S, _: &mut Tx| commit(s))
        .on_focus_change(|s: &mut S, focused: bool, _: &mut Tx| {
            if !focused {
                commit(s);
            }
        });
    col()
        .w_full()
        .gap(8.0)
        .child(
            text("Longest run (minutes)")
                .font(type_::META)
                .color(t.ink),
        )
        .child(field)
        .child(
            text(format!(
                "Every bash command stops after this long, {MIN_MINUTES} to {MAX_MINUTES} minutes. A command that asks for less keeps its own timeout."
            ))
            .font(type_::META)
            .color(t.faint)
            .wrap(),
        )
        .children(held.error.as_deref().map(|error| alert::view(t, error)))
}

pub fn half<S: Host>() -> Half<S> {
    Half {
        details: Some(details::<S>),
        poll: Some(poll::<S>),
        ..Half::default()
    }
}
