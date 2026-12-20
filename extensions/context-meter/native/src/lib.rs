//! The native half of `web.tsx`: the context meter in the composer's status line, and its popover with what
//! the context is made of.

use std::collections::HashSet;

use pi_durable_agent_native_sdk::format::tokens;
use pi_durable_agent_native_sdk::rune::{
    Color, El, Icon, Latest, ScrollSpec, Tx, col, el, icon, row, text,
};
use pi_durable_agent_native_sdk::rune_kit::{Placement, Popover};
use pi_durable_agent_native_sdk::serde_json::{self, Value};
use pi_durable_agent_native_sdk::theme::{Theme, text as type_};
use pi_durable_agent_native_sdk::{Half, Host, StatusItem, progress};
use serde::Deserialize;

/// Lucide's `chevron-right`, as `lucide-react` 1.88.0 ships it (ISC, `LICENSE.lucide`).
static CHEVRON_RIGHT: Icon = Icon {
    name: "lucide-chevron-right",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="m9 18 6-6-6-6"/></g>"#,
};
static CHEVRON_DOWN: Icon = Icon {
    name: "lucide-chevron-down",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="m6 9 6 6 6-6"/></g>"#,
};

const WARN_ABOVE: f64 = 0.7;
const DANGER_ABOVE: f64 = 0.9;
/// Web's `w-160`.
const WIDTH: f32 = 640.0;
/// shortcut: web caps the popover at 70% of the window's height; a half is not told the window's size, so this
/// is 70% of a 720-point window. Upgrade when `Host` says the window's size.
const MAX_HEIGHT: f32 = 504.0;
/// Web's row grid: `minmax(0,9rem) 1fr 4rem 3rem`.
const NAME: f32 = 144.0;
const SHARE: f32 = 64.0;
const COUNT: f32 = 48.0;

#[derive(Clone, Debug, Deserialize)]
struct Part {
    name: String,
    preview: String,
    tokens: f64,
    parts: Option<Vec<Part>>,
}

#[derive(Clone, Debug, Deserialize)]
struct Breakdown {
    model: String,
    used: f64,
    window: f64,
    calibrated: bool,
    estimate: bool,
    pending: bool,
    sections: Vec<Part>,
    tools: Vec<Part>,
}

/// What the meter was read for: a new answer, a run ending, the model, the folder, the popover opening and the
/// server's word that the system prompt changed all read it again.
#[derive(Clone, PartialEq)]
struct Reading {
    session: u64,
    busy: bool,
    model: Option<String>,
    cwd: Option<String>,
    open: bool,
    revision: u64,
}

#[derive(Default)]
struct Meter {
    read_for: Option<Reading>,
    data: Option<Breakdown>,
    answers: Latest<(Reading, Option<Breakdown>)>,
    open: bool,
    /// The parts folded open in the popover, by name.
    unfolded: HashSet<String>,
}

fn poll<S: Host>(s: &mut S, _: &mut Tx) -> bool {
    let reading = s.session().map(|session| Reading {
        session,
        busy: s.busy(),
        model: s.model().map(str::to_owned),
        cwd: s.cwd().map(str::to_owned),
        open: s.store().get::<Meter>().is_some_and(|held| held.open),
        revision: s.revision(),
    });
    let (actions, waker) = (s.actions(), s.waker());
    let held = s.store_mut().get_mut::<Meter>();
    let mut changed = false;
    if held.read_for != reading {
        // Another session's numbers are not this one's: nothing shows until its own come.
        if held.read_for.as_ref().map(|r| r.session) != reading.as_ref().map(|r| r.session) {
            held.data = None;
            changed = true;
        }
        held.read_for = reading.clone();
        if let Some(reading) = reading {
            if let Some(waker) = waker {
                held.answers.set_waker(waker);
            }
            held.answers.request(actions, move |actions| {
                let found = actions
                    .call(
                        "context-meter",
                        "breakdown",
                        Some(reading.session),
                        &Value::Null,
                    )
                    .ok()
                    .and_then(|answer| serde_json::from_value(answer).ok());
                (reading, found)
            });
        } else {
            held.data = None;
            changed = true;
        }
    }
    if let Some((reading, found)) = held.answers.take()
        && held.read_for.as_ref().map(|r| r.session) == Some(reading.session)
    {
        held.data = found;
        changed = true;
    }
    changed
}

fn tone(t: &Theme, fill: f64) -> Color {
    if fill > DANGER_ABOVE {
        t.danger
    } else if fill > WARN_ABOVE {
        t.warn
    } else {
        t.accent
    }
}

fn percent(fill: f64) -> String {
    format!("{}%", (fill * 100.0).round())
}

/// The cells of one row: what it holds, how much it weighs, and its share of the biggest row.
fn cells(t: &Theme, part: &Part, biggest: f64, lead: Option<El>) -> El {
    let name = text(part.name.clone())
        .font(type_::CODE)
        .color(t.ink)
        .max_lines(1);
    row()
        .w_full()
        .gap(12.0)
        .center_y()
        .child(
            row()
                .w(NAME)
                .gap(6.0)
                .center_y()
                .children(lead)
                .child(name.shrink()),
        )
        .child(
            text(part.preview.clone())
                .font(type_::CODE)
                .color(t.faint)
                .max_lines(1)
                .grow(1.0)
                .min_w(0.0),
        )
        .child(progress::view(t, part.tokens / biggest, t.accent, SHARE))
        .child(
            row()
                .w(COUNT)
                .justify_end()
                .child(text(tokens(part.tokens)).font(type_::CODE).color(t.muted)),
        )
}

/// A part an extension installed two or more of its tools into folds open into them.
fn part_row<S: Host>(t: &Theme, part: &Part, biggest: f64, unfolded: &HashSet<String>) -> El {
    let Some(children) = &part.parts else {
        return cells(t, part, biggest, None).key(format!("context/{}", part.name));
    };
    let open = unfolded.contains(&part.name);
    let name = part.name.clone();
    let chevron = icon(if open { &CHEVRON_DOWN } else { &CHEVRON_RIGHT }, 12.0).color(t.faint);
    col()
        .key(format!("context/{}", part.name))
        .w_full()
        .gap(4.0)
        .child(
            cells(t, part, biggest, Some(chevron))
                .role("button")
                .label(part.name.clone())
                .focusable(true)
                .keyboard_focus_only()
                .press_on_return()
                .hover_fill(t.raised.alpha(0.5))
                .on_press(move |s: &mut S, _: &mut Tx| {
                    let held = s.store_mut().get_mut::<Meter>();
                    if !held.unfolded.remove(&name) {
                        held.unfolded.insert(name.clone());
                    }
                }),
        )
        .children(open.then(|| {
            col()
                .w_full()
                .gap(4.0)
                .pl(16.0)
                .children(children.iter().map(|child| {
                    cells(t, child, biggest, None)
                        .key(format!("context/{}/{}", part.name, child.name))
                }))
        }))
}

fn group<S: Host>(
    t: &Theme,
    title: &str,
    unit: &str,
    parts: &[Part],
    unfolded: &HashSet<String>,
) -> El {
    let total: f64 = parts.iter().map(|part| part.tokens).sum();
    let biggest = parts.iter().map(|part| part.tokens).fold(1.0, f64::max);
    let count: usize = parts
        .iter()
        .map(|part| part.parts.as_ref().map_or(1, Vec::len))
        .sum();
    col()
        .key(format!("context/{title}"))
        .w_full()
        .gap(4.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(el().w(10.0).h(10.0).fill(t.accent))
                .child(text(title.to_uppercase()).font(type_::CODE).color(t.faint))
                .child(
                    text(format!("{count} {unit}"))
                        .font(type_::CODE)
                        .color(t.faint)
                        .grow(1.0),
                )
                .child(text(tokens(total)).font(type_::CODE).color(t.ink)),
        )
        .children(
            parts
                .iter()
                .map(|part| part_row::<S>(t, part, biggest, unfolded)),
        )
}

fn popup<S: Host>(t: &Theme, data: &Breakdown, unfolded: &HashSet<String>) -> El {
    let fill = if data.window > 0.0 {
        data.used / data.window
    } else {
        0.0
    };
    let note = if data.estimate {
        if data.pending {
            "Estimate: not priced by the model yet. These are the system prompt and tools, at 3.5 characters per token; the question is in the total, not the rows."
        } else {
            "Estimate: nothing has been sent yet. These are the system prompt and tools the first request will carry, at 3.5 characters per token."
        }
    } else if data.calibrated {
        "Approximate: sizes are scaled to the model's own count of the first request."
    } else {
        "Approximate: 3.5 characters per token, not the model's own count."
    };
    let label = |words: &str| {
        text(words.to_owned())
            .font(type_::CODE)
            .color(t.faint)
            .w(80.0)
    };
    let used = format!(
        "{}{}{}",
        if data.estimate { "≈" } else { "" },
        tokens(data.used),
        if data.window > 0.0 {
            format!(" of {}", tokens(data.window))
        } else {
            String::new()
        }
    );
    let context = row()
        .gap(12.0)
        .center_y()
        .child(text(used).font(type_::CODE).color(t.ink))
        .children((data.window > 0.0).then(|| progress::view(t, fill, tone(t, fill), 128.0)))
        .children(
            (data.window > 0.0).then(|| text(percent(fill)).font(type_::CODE).color(t.muted)),
        );
    col()
        .w_full()
        .max_h(MAX_HEIGHT)
        .scroll(ScrollSpec::default())
        .child(
            col()
                .w_full()
                .gap(16.0)
                .px(16.0)
                .py(16.0)
                .child(
                    col()
                        .gap(4.0)
                        .child(
                            row()
                                .child(label("model"))
                                .child(text(data.model.clone()).font(type_::CODE).color(t.ink)),
                        )
                        .child(row().center_y().child(label("context")).child(context)),
                )
                .child(group::<S>(
                    t,
                    "system prompt",
                    "sections",
                    &data.sections,
                    unfolded,
                ))
                .child(group::<S>(t, "tools", "tools", &data.tools, unfolded))
                .child(text(note).font(type_::CODE).color(t.faint).wrap().w_full()),
        )
}

fn view<S: Host>(s: &S, layer: &mut Vec<El>) -> Option<El> {
    let held = s.store().get::<Meter>()?;
    let data = held.data.as_ref().filter(|data| data.window > 0.0)?;
    let t = s.theme();
    let fill = (data.used / data.window).min(1.0);
    let chip = row()
        .key("context")
        .role("button")
        .label("context")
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
            let held = s.store_mut().get_mut::<Meter>();
            held.open = !held.open;
        })
        .child(text("context").font(type_::CODE).color(t.faint))
        .child(progress::view(t, fill, tone(t, fill), 36.0))
        .child(
            text(format!(
                "{}{}",
                if data.estimate { "≈" } else { "" },
                percent(fill)
            ))
            .font(type_::CODE)
            .color(t.faint),
        );
    Some(
        Popover::new("context-popover")
            .label("Context breakdown")
            .trigger(chip)
            .open(held.open)
            .placement(Placement::Top)
            .width(WIDTH)
            .padding(0.0)
            .close_on_escape(true)
            .focus_return(true)
            .on_close(|s: &mut S| {
                let held = s.store_mut().get_mut::<Meter>();
                held.open = false;
                held.unfolded.clear();
            })
            .child(popup::<S>(t, data, &held.unfolded))
            .build(t.kit(), layer),
    )
}

pub fn half<S: Host>() -> Half<S> {
    Half {
        status: vec![StatusItem {
            id: "context",
            slot: "composer",
            order: 0,
            view: view::<S>,
        }],
        poll: Some(poll::<S>),
        ..Half::default()
    }
}
