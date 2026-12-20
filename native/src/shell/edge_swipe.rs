//! A finger swiping right from the left edge opens the session list over the conversation on a narrow window
//! (web's `edge-swipe.ts`). Rune's `on_edge_drag` finds the finger at the edge and keeps a swipe that starts
//! along it or back toward it for the content; what is left here is how far it must travel.

use rune::{Drag, Phase};

use crate::State;

/// A swipe counts only from this close to the left edge, so code blocks and tables keep their own horizontal scroll.
pub const EDGE: f32 = 32.0;
/// How far right the finger travels before the swipe opens.
const DISTANCE: f32 = 60.0;

/// Whether a finger that has travelled `dx` right and `dy` down has swiped open: far enough, and more across
/// than up or down, as web gives up a swipe that turns vertical.
pub fn opens(dx: f32, dy: f32) -> bool {
    dx >= DISTANCE && dy.abs() <= dx
}

/// Whether a finger that has travelled `dx` right and `dy` down has turned vertical, as web gives up a swipe
/// whose `dy` passes `dx`.
pub fn abandons(dx: f32, dy: f32) -> bool {
    dy.abs() > dx
}

/// `Drag::data` is set once the swipe is over, opened or given up, so what the finger does next is not one.
pub fn swiped(s: &mut State, drag: &mut Drag) {
    if drag.phase != Phase::Move || drag.cancelled() || drag.data != 0.0 {
        return;
    }
    if abandons(drag.dx, drag.dy) {
        drag.data = 1.0;
    } else if opens(drag.dx, drag.dy) {
        drag.data = 1.0;
        s.shell.drawer = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_swipe_opens_after_60_points_unless_it_turned_vertical() {
        assert!(!opens(59.0, 0.0));
        assert!(opens(60.0, 0.0));
        assert!(opens(80.0, 80.0), "as far down as across still counts");
        assert!(opens(80.0, -70.0));
        assert!(!opens(80.0, 81.0), "web drops a swipe whose dy passes dx");
        assert!(!opens(-100.0, 0.0), "leftward is not an opening");
        assert!(abandons(10.0, 11.0) && abandons(10.0, -11.0) && !abandons(10.0, 10.0));
    }
}
