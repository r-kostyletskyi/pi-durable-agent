//! The sidebar's width, as web's `sidebar-width.ts` keeps it: 264 points by default, dragged between 204 and
//! 464, never past 40% of the window (but always at least the default), remembered between runs. Dragging
//! the edge, the arrow keys and a double press that resets are `rune-kit`'s `SplitView` grip.

use rune_kit::PaneState;

use crate::State;

/// Web's `--sidebar-w` default.
pub const USUAL: f32 = 264.0;
const MIN: f32 = 204.0;
const MAX: f32 = 464.0;
/// What an arrow key on the grip moves it by.
pub const KEY_STEP: f32 = 16.0;
/// The collapsed rail: 6 points, a 24-point button and 6 points, and the rule.
pub const RAIL: f32 = 37.0;

/// The widest the sidebar may be in a window `window` points wide: web's
/// `min(464, max(264, 40% of the window))`, so the conversation keeps its room.
pub fn cap(window: f32) -> f32 {
    MAX.min(USUAL.max(window * 0.4))
}

/// `wanted` as the sidebar will take it in that window, in whole points.
pub fn clamp(wanted: f32, window: f32) -> f32 {
    wanted.clamp(MIN, cap(window)).round()
}

/// The sidebar at its saved width; a double press on its edge returns to the default.
pub fn pane(saved: Option<f32>) -> PaneState {
    PaneState::new(USUAL)
        .range(MIN, MAX)
        .with_width(saved.unwrap_or(USUAL))
        // Web stops at the least width; it does not fold the sidebar.
        .auto_collapse(false)
}

/// A window `window` points wide holds the sidebar at the width the person left it, or under the cap; false
/// when it already is. Clamping the pane itself, not only what is drawn, is what lets a drag start from the
/// edge the person sees.
pub fn fit(s: &mut State, window: f32) -> bool {
    let width = clamp(s.shell.wanted, window);
    let moved = (s.shell.sidebar.width() - width).abs() > f32::EPSILON;
    if moved {
        s.shell.sidebar.set_width(width);
    }
    moved
}

/// The grip moved the sidebar to `wanted`: it takes the width the window allows (`cap`, of the window the
/// handler was built for) and keeps it for the next run. Persisted off the UI thread, as every pref.
pub fn changed(s: &mut State, wanted: f32, cap: f32) {
    let width = wanted.clamp(MIN, cap).round();
    s.shell.sidebar.set_width(width);
    s.shell.wanted = width;
    s.prefs.set_sidebar_width(width);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_width_stays_between_204_and_464_and_under_a_window_share_that_never_drops_below_the_default()
     {
        assert_eq!(cap(1100.0), 440.0);
        assert_eq!(cap(1600.0), 464.0);
        assert_eq!(cap(1024.0), 409.6);
        assert_eq!(cap(500.0), 264.0, "a small window still gets the default");
        assert_eq!(clamp(100.0, 1100.0), 204.0);
        assert_eq!(clamp(300.4, 1100.0), 300.0);
        assert_eq!(clamp(900.0, 1100.0), 440.0);
        assert_eq!(clamp(900.0, 3000.0), 464.0);
    }

    #[test]
    fn the_saved_width_comes_back_clamped_and_a_window_holds_the_pane_under_its_cap_and_gives_the_width_back()
     {
        assert_eq!(pane(None).width(), 264.0);
        assert_eq!(pane(Some(320.0)).width(), 320.0);
        assert_eq!(pane(Some(9999.0)).width(), 464.0);
        assert_eq!(pane(Some(10.0)).width(), 204.0);
        assert_eq!(pane(Some(400.0)).default_width(), 264.0);

        let mut s = State::with(crate::prefs::Prefs::memory());
        s.shell.sidebar = pane(Some(440.0));
        s.shell.wanted = 440.0;
        assert!(fit(&mut s, 900.0));
        assert_eq!(
            s.shell.sidebar.width(),
            360.0,
            "the pane is what a drag starts from"
        );
        assert!(!fit(&mut s, 900.0));
        assert!(fit(&mut s, 1600.0));
        assert_eq!(
            s.shell.sidebar.width(),
            440.0,
            "a bigger window gives the width back"
        );
    }
}
