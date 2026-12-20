//! How a step went, in a square on the timeline's rule.

use rune::{El, Icon, el, icon};
use rune_kit::Spinner;

use crate::theme::Theme;
use crate::turns::StepStatus;
use crate::ui::icons::{
    FILE_PLUS, FILE_TEXT, FOLDER, LIGHTBULB, MINUS, PENCIL, SEARCH, SPARKLE, TERMINAL, WRENCH, X,
};

/// The square's side: 19 pt puts its centre on the rule, 13 pt in at 22.5.
pub const SIZE: f32 = 19.0;

pub enum Tone {
    Thought,
    Status(StepStatus),
}

/// What kind of core call a step is, as its icon, else the one its extension gives; the tone says how it went.
fn tool_icon(tool: &str, theirs: Option<&'static Icon>) -> &'static Icon {
    match tool {
        "bash" => &TERMINAL,
        "read" => &FILE_TEXT,
        "edit" => &PENCIL,
        "write" => &FILE_PLUS,
        "grep" | "find" => &SEARCH,
        "ls" => &FOLDER,
        "skill" => &LIGHTBULB,
        _ => theirs.unwrap_or(&WRENCH),
    }
}

/// While it runs, and when it failed or never ran, the mark says how it stands; once done, what kind
/// of call it was. A done call that changed a file wears the warn tone, so the eye catches it.
pub fn view(t: &Theme, tone: Tone, tool: Option<&str>, theirs: Option<&'static Icon>) -> El {
    let (ink, fill, glyph) = match tone {
        Tone::Thought => (t.spark, t.spark.alpha(0.15), Some(&SPARKLE)),
        Tone::Status(StepStatus::Pending | StepStatus::Running) => {
            (t.accent, t.accent.alpha(0.15), None)
        }
        Tone::Status(StepStatus::Done) => {
            let tool = tool.unwrap_or("");
            let ink = if matches!(tool, "write" | "edit" | "skill") {
                t.warn
            } else {
                t.ok
            };
            (ink, ink.alpha(0.15), Some(tool_icon(tool, theirs)))
        }
        Tone::Status(StepStatus::Error) => (t.danger, t.danger.alpha(0.15), Some(&X)),
        Tone::Status(StepStatus::Stopped) => (t.faint, t.raised, Some(&MINUS)),
    };
    let label = match tone {
        Tone::Status(StepStatus::Error) => Some("Failed"),
        Tone::Status(StepStatus::Stopped) => Some("Did not run"),
        Tone::Status(StepStatus::Done) => Some("Done"),
        _ => None,
    };
    let mark = el().w(SIZE).h(SIZE).center().fill(fill).child(match glyph {
        // Web's Mark draws its icons at stroke 2.5 where Lucide's default is 2.
        Some(glyph) => icon(glyph, 10.0).color(ink).icon_stroke_scale(1.25),
        None => Spinner::new().size(10.0).color(ink).build(t.kit()),
    });
    match label {
        Some(label) => mark.role("img").label(label),
        None => mark,
    }
}
