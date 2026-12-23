//! The native half of `web.tsx` and `details.tsx`: a mic beside Send that records here and puts what the server
//! transcribed at the caret, and the Extensions dialog's page with the language, the model and the idle time.

mod insert;
#[cfg(any(target_os = "macos", target_os = "ios"))]
mod queue;
mod record;
#[cfg(not(any(target_os = "macos", target_os = "ios")))]
mod stream;

use std::thread;
use std::time::Duration;

use pi_durable_agent_native_sdk::rune::{
    El, Icon, Latest, TextEdit, Tx, col, icon, text, text_input,
};
use pi_durable_agent_native_sdk::rune_kit::{RadioGroup, RadioItem, SegmentedControl};
use pi_durable_agent_native_sdk::serde_json::{self, Value, json};
use pi_durable_agent_native_sdk::spinner::spinner;
use pi_durable_agent_native_sdk::theme::text as type_;
use pi_durable_agent_native_sdk::{Actions, ComposerItem, DetailsCx, Half, Host, icon_button};
use serde::Deserialize;

use record::Take;

const FOLDER: &str = "dictation";
/// Web's `size="icon"`, the composer's `size-7`.
const SQUARE: f32 = 28.0;
/// A warm-up that answers sooner than this found the model already loaded: saying so would only flicker.
const LOADING_SHOWN_AFTER: Duration = Duration::from_millis(300);
/// Web's `w-[30%]` of the dialog's page.
const FIELD: f32 = 192.0;
/// `refs.ts`'s `LANGUAGES` and their labels.
const LANGUAGES: [(&str, &str); 3] = [("auto", "Auto"), ("en", "English"), ("uk", "Ukrainian")];

/// Lucide's `mic`, as `lucide-react` 1.88.0 ships it (ISC, `LICENSE.lucide`).
static MIC: Icon = Icon {
    name: "lucide-mic",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M12 19v3"/><path d="M19 10v2a7 7 0 0 1-14 0v-2"/><rect x="9" y="2" width="6" height="13" rx="3"/></g>"#,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Idle,
    Recording,
    Transcribing,
}

#[derive(Default)]
struct Dictation {
    take: Option<Take>,
    /// What the button showed last poll: a take stops itself at the server's cap or on a failure.
    drawn: Mode,
    /// When the warm-up was asked, while it has not answered; Unix milliseconds.
    warming: Option<f64>,
    loading: bool,
    warm: Latest<Result<(), String>>,
    page: Page,
}

/// The details page's state, read each time it opens.
#[derive(Default)]
struct Page {
    asked: bool,
    current: Option<Settings>,
    idle: TextEdit,
    reads: Latest<Result<Settings, String>>,
    /// Saves go out in order but their answers need not arrive in order: only the last may draw. The turn, the
    /// settings before it, and the answer.
    saves: Latest<(u64, Settings, Result<Settings, String>)>,
    turn: u64,
}

#[derive(Clone, Debug, Deserialize)]
struct Model {
    path: String,
    name: String,
    megabytes: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    language: String,
    model: Option<String>,
    idle_minutes: f64,
    models: Vec<Model>,
}

fn settings(actions: &Actions, name: &str, args: &Value) -> Result<Settings, String> {
    let answer = actions.call(FOLDER, name, None, args)?;
    serde_json::from_value(answer).map_err(|_| "the server did not answer with settings".to_owned())
}

fn mode(held: &Dictation) -> Mode {
    match &held.take {
        None => Mode::Idle,
        Some(take) if take.listening() => Mode::Recording,
        Some(_) => Mode::Transcribing,
    }
}

fn poll<S: Host>(s: &mut S, tx: &mut Tx) -> bool {
    let (actions, waker, now, open) = (s.actions(), s.waker(), s.now(), s.session().is_some());
    let showing = s.details_open() == Some(FOLDER);
    let held = s.store_mut().get_mut::<Dictation>();
    if let Some(waker) = waker {
        held.warm.set_waker(waker.clone());
        held.page.reads.set_waker(waker.clone());
        held.page.saves.set_waker(waker);
    }
    let mut changed = false;
    if let Some(take) = &held.take {
        take.seen();
    }
    // Leaving the conversation drops the recording, as web's unmounted mic does: nothing comes back to it.
    if !open {
        held.take = None;
    }
    if let Some(answer) = held.warm.take() {
        held.warming = None;
        if let Err(error) = answer {
            s.notify(tx, error);
        }
    }
    let held = s.store_mut().get_mut::<Dictation>();
    let loading = held
        .warming
        .is_some_and(|since| now - since >= LOADING_SHOWN_AFTER.as_secs_f64() * 1000.0);
    changed |= held.loading != loading;
    held.loading = loading;
    if let Some(result) = held.take.as_ref().and_then(Take::result) {
        held.take = None;
        match result {
            // Web's mic writes into whichever conversation is open when the words come.
            Ok(words) => {
                if let Some((draft, selected)) = s.draft() {
                    let (value, caret) = insert::insert(draft, selected, &words);
                    s.set_draft(value, caret);
                }
            }
            Err(error) => s.notify(tx, error),
        }
    }
    let held = s.store_mut().get_mut::<Dictation>();
    let now_mode = mode(held);
    changed |= held.drawn != now_mode;
    held.drawn = now_mode;
    changed | poll_page(s, tx, actions, showing)
}

fn press<S: Host>(s: &mut S, _: &mut Tx) {
    let (actions, waker, now) = (s.actions(), s.waker(), s.now());
    let held = s.store_mut().get_mut::<Dictation>();
    match mode(held) {
        Mode::Transcribing => {}
        Mode::Recording => {
            if let Some(take) = &held.take {
                take.stop();
            }
        }
        Mode::Idle => {
            held.take = Some(Take::start(actions.clone(), waker.clone()));
            // Loads the model now, so it is ready by the time the person stops speaking.
            held.warming = Some(now);
            held.warm.request(actions, |actions| {
                actions.call(FOLDER, "warm", None, &Value::Null).map(drop)
            });
            if let Some(waker) = waker {
                thread::spawn(move || {
                    thread::sleep(LOADING_SHOWN_AFTER);
                    waker();
                });
            }
        }
    }
}

/// Idle is the plain mic; recording says so in red; transcribing or loading the model waits in yellow.
fn view<S: Host>(s: &S, _: &mut Vec<El>) -> Option<El> {
    s.session()?;
    let t = s.theme();
    let held = s.store().get::<Dictation>();
    let mode = held.map_or(Mode::Idle, mode);
    let loading = held.is_some_and(|held| held.loading);
    let said = match mode {
        Mode::Recording => "Stop dictating",
        Mode::Transcribing => "Transcribing…",
        Mode::Idle => "Dictate on this machine",
    };
    let label = if loading {
        format!("{said} (loading the model)")
    } else {
        said.to_owned()
    };
    let tint = match mode {
        Mode::Recording => t.danger,
        Mode::Transcribing => t.warn,
        Mode::Idle if loading => t.warn,
        Mode::Idle => t.muted,
    };
    let button = icon_button::with(
        t,
        "dictation",
        &label,
        icon(&MIC, 16.0).color(tint),
        SQUARE,
        Some(mode == Mode::Recording),
    );
    // Ghost's raised hover would paint over the state, so a recording names its own.
    let button = if mode == Mode::Recording {
        button
            .fill(t.danger.alpha(0.2))
            .hover_fill(t.danger.alpha(0.2))
    } else {
        button
    };
    Some(button.on_press(press::<S>))
}

fn poll_page<S: Host>(s: &mut S, tx: &mut Tx, actions: Actions, showing: bool) -> bool {
    let page = &mut s.store_mut().get_mut::<Dictation>().page;
    if !showing {
        if page.asked {
            *page = Page::default();
            return true;
        }
        return false;
    }
    if !page.asked {
        page.asked = true;
        page.reads.request(actions, |actions| {
            settings(&actions, "settings", &Value::Null)
        });
    }
    let mut changed = false;
    let mut failure = None;
    if let Some(answer) = page.reads.take() {
        match answer {
            Ok(found) => page.show(found),
            Err(error) => failure = Some(error),
        }
        changed = true;
    }
    if let Some((turn, before, answer)) = page.saves.take() {
        // A refusal puts the boxes back to what the server holds.
        let (shown, error) = match answer {
            Ok(found) => (found, None),
            Err(error) => (before, Some(error)),
        };
        if turn == page.turn {
            page.show(shown);
        }
        failure = failure.or(error);
        changed = true;
    }
    if let Some(error) = failure {
        s.notify(tx, error);
    }
    changed
}

impl Page {
    fn show(&mut self, found: Settings) {
        self.idle = TextEdit::new(found.idle_minutes.to_string());
        self.current = Some(found);
    }

    /// One `saveSettings` for all three fields, whatever the idle box holds; the choice shows at once.
    fn save(&mut self, actions: Actions, language: Option<String>, model: Option<Option<String>>) {
        let Some(before) = self.current.clone() else {
            return;
        };
        let typed = self.idle.text.trim();
        // Not a number goes as `null`, as web's `Number("x")` does, and the server says what it wants.
        let idle = if typed.is_empty() {
            Some(before.idle_minutes)
        } else {
            typed.parse::<f64>().ok().filter(|idle| idle.is_finite())
        };
        let wanted = Settings {
            language: language.unwrap_or_else(|| before.language.clone()),
            model: model.unwrap_or_else(|| before.model.clone()),
            idle_minutes: idle.unwrap_or(before.idle_minutes),
            models: before.models.clone(),
        };
        let args =
            json!({ "language": wanted.language, "model": wanted.model, "idleMinutes": idle });
        self.current = Some(wanted);
        self.turn += 1;
        let turn = self.turn;
        self.saves.request(actions, move |actions| {
            (turn, before, settings(&actions, "saveSettings", &args))
        });
    }
}

fn change<S: Host>(s: &mut S, language: Option<String>, model: Option<Option<String>>) {
    let actions = s.actions();
    s.store_mut()
        .get_mut::<Dictation>()
        .page
        .save(actions, language, model);
}

/// A number is saved when it is done, never per keystroke: on Return, and on leaving the box.
fn commit_idle<S: Host>(s: &mut S) {
    let page = &mut s.store_mut().get_mut::<Dictation>().page;
    let Some(current) = &page.current else {
        return;
    };
    let typed = page.idle.text.trim();
    if typed.is_empty() || typed.parse::<f64>().ok() == Some(current.idle_minutes) {
        page.idle = TextEdit::new(current.idle_minutes.to_string());
        return;
    }
    change(s, None, None);
}

fn details<S: Host>(s: &S, cx: &DetailsCx) -> El {
    let t = s.theme();
    // Actions come from the server half, which is not there while the folder is off or failed.
    if !cx.enabled {
        return text("Turn Dictation on to change these settings.")
            .font(type_::META)
            .color(t.muted);
    }
    if !cx.installed {
        return text("Dictation did not load; the settings are unavailable.")
            .font(type_::META)
            .color(t.muted);
    }
    let Some((page, current)) = s
        .store()
        .get::<Dictation>()
        .and_then(|held| Some((&held.page, held.page.current.as_ref()?)))
    else {
        return spinner(14.0, t.faint);
    };
    let note = |words: &str| {
        text(words.to_owned())
            .font(type_::META)
            .color(t.muted)
            .wrap()
    };
    let heading = |words: &str| text(words.to_owned()).font(type_::META).color(t.faint);
    let chosen = LANGUAGES.iter().position(|(id, _)| *id == current.language);
    let labels = LANGUAGES.map(|(_, label)| label);
    let languages = SegmentedControl::new(&labels, chosen)
        .key("dictation-language")
        .label("Language")
        .fit()
        .on_pick(|s: &mut S, index: usize, _: &mut Tx| {
            if let Some((id, _)) = LANGUAGES.get(index) {
                change(s, Some((*id).to_owned()), None);
            }
        })
        .build(t.kit());
    let mut models = RadioGroup::new()
        .key("dictation-model")
        .label("Model")
        .hide_label()
        .gap(8.0)
        .item(
            RadioItem::new("Auto (first Handy model found)", current.model.is_none())
                .key("dictation-model/auto")
                .on_select(|s: &mut S| change(s, None, Some(None))),
        );
    for model in &current.models {
        let path = model.path.clone();
        models = models.item(
            RadioItem::new(
                format!("{} ({} MB)", model.name, model.megabytes),
                current.model.as_deref() == Some(model.path.as_str()),
            )
            .key(format!("dictation-model/{}", model.path))
            .on_select(move |s: &mut S| change(s, None, Some(Some(path.clone())))),
        );
    }
    let idle = text_input(&page.idle, type_::UI)
        .key("dictation-idle-minutes")
        .label("Idle time (minutes)")
        .color(t.ink)
        .single_line()
        .w(FIELD)
        .px(10.0)
        .py(6.0)
        .border(1.0, t.edge)
        .on_edit(|s: &mut S| &mut s.store_mut().get_mut::<Dictation>().page.idle)
        .on_submit(|s: &mut S, _: &mut Tx| commit_idle(s))
        .on_focus_change(|s: &mut S, focused: bool, _: &mut Tx| {
            if !focused {
                commit_idle(s);
            }
        });
    col()
        .w_full()
        .gap(8.0)
        .child(heading("Language"))
        .child(languages)
        .child(note(
            "Auto lets the model detect the language from the recording.",
        ))
        .child(heading("Model"))
        .child(if current.models.is_empty() {
            note("No Handy whisper or parakeet GGUF under ~/.cache/huggingface/hub.")
        } else {
            models.build(t.kit())
        })
        .child(text("Idle time (minutes)").font(type_::META).color(t.ink))
        .child(idle)
        .child(
            text("0 lets the model go right after each dictation.")
                .font(type_::META)
                .color(t.faint)
                .wrap(),
        )
}

pub fn half<S: Host>() -> Half<S> {
    Half {
        composer: vec![ComposerItem {
            id: "mic",
            view: view::<S>,
        }],
        details: Some(details::<S>),
        poll: Some(poll::<S>),
        ..Half::default()
    }
}
