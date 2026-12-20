//! One step of an open group: a mark on the timeline's rule, then what the step was.
//! A tool call is one line for now (its name, what it was about, what it came to); web opens it into
//! its arguments, output, diff and images.

use rune::{Color, El, col, el, row, text};

use super::{mark, thought_body};
use crate::State;
use crate::format::duration;
use crate::step_summary::{Tone, outcome_of, skill_of, subject_of};
use crate::theme::{Theme, text as type_, text::semibold, text::tabular};
use crate::transcript::fold::fold;
use crate::turns::{Step, ToolStep};

/// A step's line is 34 pt: the 13 pt of indent lands the mark's centre on the rule.
const LINE: f32 = 34.0;
const INDENT: f32 = 13.0;
/// Under a step's line, in line with its label: the indent, the mark and the row's 10 pt gap.
const BODY_INDENT: f32 = 42.0;

pub fn view(s: &State, step: &Step, first: bool, last: bool, streaming: bool) -> El {
    match step {
        Step::Thinking { key, text, .. } => thinking(s, key, text, first, last, streaming),
        Step::Tool(tool) => tool_line(s, step, tool, first, last),
    }
}

/// The mark on the rule: the rule runs through it and stops 3 pt short, as web's ring cuts it.
fn gutter(t: &Theme, mark: El, first: bool, last: bool) -> El {
    let rule = |drawn: bool| {
        let segment = el().w(1.0).grow(1.0);
        if drawn { segment.fill(t.edge) } else { segment }
    };
    col()
        .w(mark::SIZE)
        .self_stretch()
        .items_center()
        .gap(3.0)
        .child(rule(!first))
        .child(mark)
        .child(rule(!last))
}

fn thinking(s: &State, key: &str, words: &str, first: bool, last: bool, streaming: bool) -> El {
    let t = &s.theme;
    let header = row()
        .w_full()
        .min_h(LINE)
        .pl(INDENT)
        .pr(14.0)
        .gap(10.0)
        .hover_fill(t.raised.alpha(0.5))
        .child(gutter(
            t,
            mark::view(t, mark::Tone::Thought, None),
            first,
            last,
        ))
        .child(
            text(if streaming { "Thinking…" } else { "Thought" })
                .font(semibold(type_::CODE))
                // Web shimmers live words between faint and ink; here they rest in the reduced-motion colour.
                .color(if streaming { t.muted } else { t.ink })
                .self_center(),
        );
    let (trigger, body) = fold(s, key, "Thought", header, || {
        col()
            .w_full()
            .pl(BODY_INDENT)
            .pr(14.0)
            .pt(6.0)
            .pb(12.0)
            .child(thought_body::view(t, words))
    });
    col().key(key).w_full().child(trigger).children(body)
}

fn tool_line(s: &State, step: &Step, tool: &ToolStep, first: bool, last: bool) -> El {
    let t = &s.theme;
    let skill = skill_of(step);
    let subject = subject_of(tool.name, tool.args).unwrap_or_default();
    let outcome = outcome_of(tool);
    let took = tool.result.and_then(|result| result.duration_ms);
    let mark = mark::view(
        t,
        mark::Tone::Status(tool.status),
        Some(if skill.is_some() { "skill" } else { tool.name }),
    );
    let outcome = outcome.map(|outcome| {
        let ink: Color = match outcome.tone {
            Some(Tone::Ok) => t.ok,
            Some(Tone::Danger) => t.danger,
            None => t.muted,
        };
        let font = tabular(type_::CODE);
        let line = match outcome.counts {
            // Lines added in green and removed in red, a side with none left out.
            Some((added, removed)) => row()
                .gap(6.0)
                .children(
                    (added > 0 || removed == 0)
                        .then(|| text(format!("+{added}")).font(font).color(t.ok)),
                )
                .children(
                    (removed > 0).then(|| text(format!("−{removed}")).font(font).color(t.danger)),
                ),
            None => row().child(text(outcome.text).font(font).color(ink).max_lines(1)),
        };
        // Web caps the outcome at 40% of the line.
        let line = line.shrink().max_w_frac(0.4).self_center();
        match took {
            Some(took) => line.help(format!("took {}", duration(took))),
            None => line,
        }
    });
    row()
        .key(tool.key.clone())
        .w_full()
        .min_h(LINE)
        .pl(INDENT)
        .pr(14.0)
        .gap(10.0)
        .child(gutter(t, mark, first, last))
        .child(
            text(skill.clone().unwrap_or_else(|| tool.name.to_owned()))
                .font(semibold(type_::CODE))
                .color(if skill.is_some() { t.warn } else { t.ink })
                .truncate()
                .max_w_frac(0.45)
                .self_center(),
        )
        .child(
            text(subject)
                .font(type_::CODE)
                .color(t.muted)
                .truncate()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .self_center(),
        )
        .children(outcome)
}
