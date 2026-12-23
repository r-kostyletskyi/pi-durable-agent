//! One step of an open group: a mark on the timeline's rule, then what the step was.
//! A tool call is a line (its name, what it was about, what it came to) that opens into its body.

use rune::{Color, El, col, el, row, text};

use super::{mark, step_body, thought_body};
use crate::format::duration;
use crate::step_summary::{Tone, arg_of, calls_summary, outcome_of, skill_of, subject_of};
use crate::theme::{Theme, text as type_, text::semibold, text::tabular};
use crate::transcript::fold::{fold, fold_with};
use crate::turns::{Step, StepStatus, ToolStep};
use crate::ui::diff;
use crate::{State, extensions};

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
            mark::view(t, mark::Tone::Thought, None, None),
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

/// A call a script made, as a line of the script's own timeline.
pub fn call_line(s: &State, call: &ToolStep, first: bool, last: bool) -> El {
    tool_line(s, &Step::Tool(call.clone()), call, first, last)
}

fn tool_line(s: &State, step: &Step, tool: &ToolStep, first: bool, last: bool) -> El {
    let t = &s.theme;
    let skill = skill_of(step);
    // A script has no path or command of its own: its line says what its calls did.
    let subject = subject_of(tool.name, tool.args)
        .or_else(|| calls_summary(tool))
        .unwrap_or_default();
    let outcome = outcome_of(tool);
    let took = tool.result.and_then(|result| result.duration_ms);
    let mark = mark::view(
        t,
        mark::Tone::Status(tool.status),
        Some(if skill.is_some() { "skill" } else { tool.name }),
        extensions::tool_icon(s, tool.name),
    );
    let outcome = outcome.map(|outcome| {
        let ink: Color = match outcome.tone {
            Some(Tone::Ok) => t.ok,
            Some(Tone::Danger) => t.danger,
            None => t.muted,
        };
        let line = match outcome.counts {
            Some((added, removed)) => diff::counts(t, added, removed),
            None => row().child(
                text(outcome.text)
                    .font(tabular(type_::CODE))
                    .color(ink)
                    .truncate()
                    .min_w(0.0),
            ),
        };
        // Web caps the outcome at 40% of the line.
        let line = line.shrink().min_w(0.0).max_w_frac(0.4).self_center();
        match took {
            Some(took) => line.help(format!("took {}", duration(took))),
            None => line,
        }
    });
    let header = row()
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
        .children(outcome);
    // An edit's card is made when its step is open and its result is here, whichever comes later:
    // parsing a patch is not done for every step that might open.
    let edit = !tool.nested
        && tool.status != StepStatus::Error
        && (tool.result.is_some_and(|result| result.diff.is_some())
            || (tool.result.is_none() && tool.name == "edit"));
    let (call, path) = (tool.id.to_owned(), arg_of(tool.args, "path"));
    let (trigger, body) = fold_with(
        s,
        &tool.key,
        tool.name,
        header.hover_fill(t.raised.alpha(0.5)),
        move |s| {
            if edit {
                diff::wanted(s, &call, path.clone());
            }
        },
        || {
            col()
                .w_full()
                .pl(BODY_INDENT)
                .pr(14.0)
                .pt(6.0)
                .pb(12.0)
                .child(step_body::view(s, tool))
        },
    );
    col()
        .key(tool.key.clone())
        .w_full()
        .child(trigger)
        .children(body)
}
