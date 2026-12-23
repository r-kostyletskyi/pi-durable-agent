//! The mark of a session's state, web's `.state-mark`: 8 points square, the same in every list. Working is
//! four quadrants with one lit, stepping round them as web's `state-quadrant` does (top left held under
//! reduced motion), finished and not viewed is a solid square, idle an outline.

use rune::{Color, Cycle, DotCycle, DotCycleDot, El, el};

use crate::protocol::SessionSummary;
use crate::theme::Theme;

/// The mark's side, and a working quadrant's (web's `--q`: 3.5 with a point between).
const SIDE: f32 = 8.0;
const QUADRANT: f32 = 3.5;
/// An idle outline's width and the opacity it is drawn at, and the dim quadrants' opacity.
const OUTLINE: f32 = 1.5;
const IDLE: f32 = 0.55;
const DIM: f32 = 0.28;
/// Web's loop: 1.6 s, the lit quadrant held a quarter of it at each stop.
const LOOP: f32 = 1.6;
const LIT: &[(f32, f32)] = &[(0.0, 1.0), (0.25, 1.0), (0.25, DIM), (1.0, DIM)];
/// Web's order: bottom left, top left, top right, bottom right; each dot is lit from `phase` of the way round.
const FAR: f32 = QUADRANT + 1.0;
const QUADRANTS: [DotCycleDot; 4] = [
    quadrant(0.0, FAR, 0.0, DIM),
    quadrant(0.0, 0.0, 0.25, 1.0),
    quadrant(FAR, 0.0, 0.5, DIM),
    quadrant(FAR, FAR, 0.75, DIM),
];

/// A session working through `working` sessions it started, while it does nothing itself: web's "delegated".
fn delegated(session: &SessionSummary, working: usize) -> bool {
    session.mark.is_none() && !session.busy && working > 0
}

/// The words for a screen reader, and the place a tooltip would go: `None` for an idle session. An extension's
/// `mark` is its own words.
pub fn label(session: &SessionSummary, working: usize) -> Option<String> {
    if let Some(mark) = &session.mark {
        Some(mark.clone())
    } else if session.busy {
        Some("Working".to_owned())
    } else if delegated(session, working) {
        Some(format!(
            "{working} {} working",
            if working == 1 { "agent" } else { "agents" }
        ))
    } else if session.unseen {
        Some("Finished, not viewed".to_owned())
    } else {
        None
    }
}

pub fn view(t: &Theme, session: &SessionSummary) -> El {
    view_with(t, session, 0)
}

/// `working`: how many sessions it started are at work, which gives an idle one the working mark in the agent colour.
pub fn view_with(t: &Theme, session: &SessionSummary, working: usize) -> El {
    let mark = if session.mark.is_some() {
        // Held where it stopped, which only an extension can say.
        el().w(SIDE).h(SIDE).fill(t.warn)
    } else if session.busy {
        self::working(t.accent)
    } else if delegated(session, working) {
        self::working(t.agent)
    } else if session.unseen {
        el().w(SIDE).h(SIDE).fill(t.ok)
    } else {
        el().w(SIDE).h(SIDE).border(OUTLINE, t.faint).opacity(IDLE)
    };
    // A readout, not a control: a tab stop before every row's title would be noise. Hovering says what an extension
    // holds it for, or how many agents work; "Working" and "Finished" are the colour's own words, as web's tooltip has it.
    match label(session, working) {
        Some(words) => {
            let tip = session
                .mark
                .clone()
                .or_else(|| delegated(session, working).then(|| words.clone()));
            let mark = mark.role("status").label(words);
            match tip {
                Some(tip) => mark.help(tip),
                None => mark,
            }
        }
        None => mark.a11y_hidden(),
    }
}

const fn quadrant(x: f32, y: f32, phase: f32, still: f32) -> DotCycleDot {
    DotCycleDot {
        x,
        y,
        size: QUADRANT,
        radius: 0.0,
        still,
        cycle: Some(Cycle {
            period: LOOP,
            phase,
            stops: LIT,
            still,
            fps: 30.0,
        }),
    }
}

fn working(ink: Color) -> El {
    el().w(SIDE).h(SIDE).dot_cycle(DotCycle {
        view: SIDE,
        color: ink,
        fps: 30.0,
        dots: &QUADRANTS,
        essential: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(json: serde_json::Value) -> SessionSummary {
        let mut base = serde_json::json!({"id": 1, "title": "t", "busy": false, "archived": false, "activeAt": 1, "unseen": false});
        base.as_object_mut()
            .unwrap()
            .extend(json.as_object().unwrap().clone());
        serde_json::from_value(base).unwrap()
    }

    #[test]
    fn one_quadrant_is_lit_at_a_time_going_round_as_on_web() {
        let lit = |t: f64| {
            let on: Vec<usize> = (0..4)
                .filter(|&i| QUADRANTS[i].cycle.unwrap().sample(t) == 1.0)
                .collect();
            assert_eq!(on.len(), 1, "at {t}s");
            (QUADRANTS[on[0]].x, QUADRANTS[on[0]].y)
        };
        let order: Vec<_> = [0.2, 0.6, 1.0, 1.4, 1.8].into_iter().map(lit).collect();
        assert_eq!(
            order,
            [(0.0, FAR), (0.0, 0.0), (FAR, 0.0), (FAR, FAR), (0.0, FAR)]
        );
        assert_eq!(QUADRANTS.map(|q| q.still), [DIM, 1.0, DIM, DIM]);
    }

    #[test]
    fn the_mark_says_what_an_extension_holds_then_working_then_agents_then_unseen_then_nothing() {
        let said = |json, working| label(&session(json), working);
        assert_eq!(
            said(serde_json::json!({"mark": "Paused", "busy": true}), 0).as_deref(),
            Some("Paused")
        );
        assert_eq!(
            said(serde_json::json!({"busy": true}), 3).as_deref(),
            Some("Working")
        );
        assert_eq!(
            said(serde_json::json!({}), 1).as_deref(),
            Some("1 agent working")
        );
        assert_eq!(
            said(serde_json::json!({"unseen": true}), 2).as_deref(),
            Some("2 agents working")
        );
        assert_eq!(
            said(serde_json::json!({"unseen": true}), 0).as_deref(),
            Some("Finished, not viewed")
        );
        assert_eq!(said(serde_json::json!({}), 0), None);
    }
}
