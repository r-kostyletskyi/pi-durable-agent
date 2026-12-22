//! Pi's thinking and tool calls between two of its words, as one card: a line that says what they
//! did, how many failed, and how long they took. Folded by default, also while live; it opens into
//! a timeline with one line per step.

use rune::{El, col, row, text};

use super::{group_images, step_row, thought_body};
use crate::State;
use crate::format::duration;
use crate::step_summary::{failed_calls, skill_of, summarize};
use crate::theme::text::{self as type_, tabular};
use crate::transcript::badge::{Tone, badge};
use crate::transcript::fold::{chevron, fold};
use crate::turns::{Group, Step, StepStatus};
use crate::ui::icons::LIGHTBULB;

pub fn view(s: &State, group: &Group) -> El {
    let t = &s.theme;
    let open = s.opened.contains(&group.key);
    let last = group.steps.last();
    let thinking = group.live
        && matches!(
            last,
            Some(Step::Thinking {
                streaming: true,
                ..
            })
        );
    // A script's failed calls count too; a script that failed with them counts once for them.
    let failed: usize = group
        .steps
        .iter()
        .map(|step| match step {
            Step::Tool(tool) => {
                usize::from(tool.status == StepStatus::Error).max(failed_calls(tool))
            }
            Step::Thinking { .. } => 0,
        })
        .sum();
    let mut skills: Vec<String> = Vec::new();
    for name in group.steps.iter().filter_map(skill_of) {
        if !skills.contains(&name) {
            skills.push(name);
        }
    }
    let until = if group.live {
        Some(s.now)
    } else {
        group.ended_at
    };
    let took = group
        .started_at
        .zip(until)
        .map(|(from, to)| duration(to - from));
    let summary = summarize(&group.steps, thinking);
    let header = row()
        .w_full()
        .min_h(36.0)
        .px(12.0)
        .gap(10.0)
        .center_y()
        .hover_fill(t.raised.alpha(0.5))
        .hover_group()
        .child(chevron(open, 14.0, t.faint))
        .child(
            text(summary.clone())
                .font(type_::UI)
                // Web shimmers live words; here they rest in the reduced-motion colour.
                .color(t.muted)
                .group_color(t.ink)
                .truncate()
                .grow(1.0)
                .shrink()
                .min_w(0.0),
        )
        .children(skills.iter().map(|name| {
            badge(t, Tone::Warn, name.clone(), Some(&LIGHTBULB), true)
                .key(format!("{}/skill/{name}", group.key))
        }))
        .children(
            (failed > 0).then(|| badge(t, Tone::Danger, format!("{failed} failed"), None, true)),
        )
        .children(took.map(|took| {
            text(took)
                .font(tabular(type_::CODE))
                .color(if group.live { t.accent } else { t.faint })
                .max_lines(1)
        }));
    // A lone thought opens into its words; anything else into the timeline.
    let (trigger, body) = fold(s, &group.key, &summary, header, || {
        match group.steps.as_slice() {
            [Step::Thinking { text, .. }] => col()
                .w_full()
                .px(12.0)
                .py(10.0)
                .child(thought_body::view(t, text)),
            steps => col()
                .w_full()
                .py(6.0)
                .children(steps.iter().enumerate().map(|(at, step)| {
                    step_row::view(
                        s,
                        step,
                        at == 0,
                        at + 1 == steps.len(),
                        group.live
                            && matches!(
                                step,
                                Step::Thinking {
                                    streaming: true,
                                    ..
                                }
                            ),
                    )
                })),
        }
    });
    // Web's pane: a square 1 pt soft border, and a rule under the header while it is open.
    let card = col()
        .key(group.key.clone())
        .w_full()
        .border(1.0, t.edge_soft)
        .border_layout()
        .child(if body.is_some() {
            trigger.border_sides([0.0, 0.0, 1.0, 0.0], t.edge_soft)
        } else {
            trigger
        })
        .children(body);
    match group_images::view(s, &group.key, &group.steps) {
        Some(images) => col().w_full().gap(10.0).child(card).child(images),
        None => card,
    }
}
