//! The mark of a session's state, web's `.state-mark`: 8 points square, the same in every list. Working is
//! four quadrants with the first lit (web's reduced-motion look: this one does not move), finished and not
//! viewed is a solid square, idle an outline.

use rune::{Color, El, el, row};

use crate::protocol::SessionSummary;
use crate::theme::Theme;

/// The mark's side, and a working quadrant's (web's `--q`: 3.5 with a point between).
const SIDE: f32 = 8.0;
const QUADRANT: f32 = 3.5;
/// An idle outline's width and the opacity it is drawn at, and the dim quadrants' opacity.
const OUTLINE: f32 = 1.5;
const IDLE: f32 = 0.55;
const DIM: f32 = 0.28;

/// The words for a screen reader, and the place a tooltip would go: `None` for an idle session.
pub fn label(session: &SessionSummary) -> Option<&'static str> {
    if session.busy {
        Some("Working")
    } else if session.unseen {
        Some("Finished, not viewed")
    } else {
        None
    }
}

pub fn view(t: &Theme, session: &SessionSummary) -> El {
    let mark = if session.busy {
        working(t.accent)
    } else if session.unseen {
        el().w(SIDE).h(SIDE).fill(t.ok)
    } else {
        el().w(SIDE).h(SIDE).border(OUTLINE, t.faint).opacity(IDLE)
    };
    // A readout, not a control: a tab stop before every row's title would be noise.
    match label(session) {
        Some(words) => mark.role("status").label(words),
        None => mark.a11y_hidden(),
    }
}

fn working(ink: Color) -> El {
    let cell = |lit: bool| {
        el().w(QUADRANT)
            .h(QUADRANT)
            .fill(ink)
            .opacity(if lit { 1.0 } else { DIM })
    };
    let line = |first: bool| row().gap(1.0).child(cell(first)).child(cell(false));
    rune::col().gap(1.0).child(line(true)).child(line(false))
}
