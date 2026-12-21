//! The native half of `web.tsx`: the pause control beside Stop while a run goes, and the same command in a
//! session's menu, so one conversation can be held while another is open.

use pi_durable_agent_native_sdk::rune::{El, Icon, Latest, Tx, icon};
use pi_durable_agent_native_sdk::serde_json::Value;
use pi_durable_agent_native_sdk::{
    Actions, ComposerItem, Half, Host, SessionMenuItem, SessionRow, icon_button,
};

/// Lucide's `pause` and `play`, as `lucide-react` 1.88.0 ships them (ISC, `LICENSE.lucide`), filled as web's
/// `fill-current` draws them.
static PAUSE: Icon = Icon {
    name: "lucide-pause-filled",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="currentColor"><rect x="14" y="3" width="5" height="18" rx="1"/><rect x="5" y="3" width="5" height="18" rx="1"/></g>"#,
};
static PLAY: Icon = Icon {
    name: "lucide-play-filled",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="currentColor"><path d="M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z"/></g>"#,
};

/// The same two as the menu's lead, outlined as web's menu draws them.
static PAUSE_LINE: Icon = Icon {
    name: "lucide-pause",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><rect x="14" y="3" width="5" height="18" rx="1"/><rect x="5" y="3" width="5" height="18" rx="1"/></g>"#,
};
static PLAY_LINE: Icon = Icon {
    name: "lucide-play",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z"/></g>"#,
};

/// What the server's row says of a held session (`refs.ts`'s `MARK`).
const MARK: &str = "Paused";
/// Web's `size="icon"`, the composer's `size-7`.
const SQUARE: f32 = 28.0;

/// The step a hold belongs to: another session or another run starts unpaused.
type Step = (u64, bool);

#[derive(Default)]
struct Pause {
    step: Option<Step>,
    paused: bool,
    reads: Latest<(Step, Result<bool, String>)>,
    /// A press beside Stop: the step, what it asked for, and the server's answer.
    saves: Latest<(Step, bool, Result<bool, String>)>,
    /// A session menu's command: only its failure is said.
    runs: Latest<Result<(), String>>,
}

fn paused(actions: &Actions, name: &str, session: u64) -> Result<bool, String> {
    actions
        .call("pause", name, Some(session), &Value::Null)?
        .get("paused")
        .and_then(Value::as_bool)
        .ok_or_else(|| "the state must be { paused: boolean }".to_owned())
}

fn poll<S: Host>(s: &mut S, tx: &mut Tx) -> bool {
    let step = s.session().map(|id| (id, s.busy()));
    let (actions, waker) = (s.actions(), s.waker());
    let held = s.store_mut().get_mut::<Pause>();
    if let Some(waker) = waker {
        held.reads.set_waker(waker.clone());
        held.saves.set_waker(waker.clone());
        held.runs.set_waker(waker);
    }
    let mut changed = false;
    if held.step != step {
        held.step = step;
        held.paused = false;
        changed = true;
        // A state nobody can read leaves the button as it is; the hold itself still works.
        if let Some((id, true)) = step {
            held.reads.request(actions, move |actions| {
                ((id, true), paused(&actions, "state", id))
            });
        }
    }
    if let Some((asked, answer)) = held.reads.take()
        && Some(asked) == held.step
        && let Ok(value) = answer
    {
        changed |= held.paused != value;
        held.paused = value;
    }
    if let Some((asked, wanted, answer)) = held.saves.take()
        && Some(asked) == held.step
    {
        held.paused = answer.unwrap_or(!wanted);
        changed = true;
    }
    if let Some(Err(error)) = held.runs.take() {
        s.notify(tx, error);
        changed = true;
    }
    changed
}

fn press<S: Host>(s: &mut S, _: &mut Tx) {
    let actions = s.actions();
    let held = s.store_mut().get_mut::<Pause>();
    let Some(step) = held.step else {
        return;
    };
    let wanted = !held.paused;
    held.paused = wanted;
    held.saves.request(actions, move |actions| {
        let name = if wanted { "pause" } else { "resume" };
        (step, wanted, paused(&actions, name, step.0))
    });
}

fn view<S: Host>(s: &S, _: &mut Vec<El>) -> Option<El> {
    if s.session().is_none() || !s.busy() {
        return None;
    }
    let t = s.theme();
    let held = s.store().get::<Pause>().is_some_and(|held| held.paused);
    let label = if held {
        "Resume"
    } else {
        "Pause after this step"
    };
    let button = if held {
        // A held step is yellow on its own fill: ghost's ink and its raised hover would paint over both.
        icon_button::with(
            t,
            "pause",
            label,
            icon(&PLAY, 12.0).color(t.warn),
            SQUARE,
            None,
        )
        .fill(t.warn.alpha(0.2))
        .hover_fill(t.warn.alpha(0.3))
    } else {
        icon_button::with(
            t,
            "pause",
            label,
            icon(&PAUSE, 12.0).color(t.muted),
            SQUARE,
            None,
        )
    };
    Some(button.on_press(press::<S>))
}

fn held(row: &SessionRow<'_>) -> bool {
    row.mark == Some(MARK)
}

fn run<S: Host>(s: &mut S, _: &mut Tx, session: u64) {
    let actions = s.actions();
    s.store_mut()
        .get_mut::<Pause>()
        .runs
        .request(actions, move |actions| {
            paused(&actions, "toggle", session).map(drop)
        });
}

pub fn half<S: Host>() -> Half<S> {
    Half {
        composer: vec![ComposerItem {
            id: "pause",
            view: view::<S>,
        }],
        // One item that says what pressing it does: a held row offers the way out, not a second hold.
        session_menu: vec![SessionMenuItem {
            id: "pause",
            label: |row| {
                if held(row) {
                    "Resume".to_owned()
                } else {
                    "Pause after this step".to_owned()
                }
            },
            icon: |row| if held(row) { &PLAY_LINE } else { &PAUSE_LINE },
            run: run::<S>,
            submenu: None,
        }],
        poll: Some(poll::<S>),
        ..Half::default()
    }
}
