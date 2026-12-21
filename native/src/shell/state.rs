//! What the frame around the conversation keeps: the full-window session list on a narrow one, the sidebar's width and its
//! fold, the working-sessions menu, and the flags of the places later steps fill (search, settings).

use rune_kit::{MenuState, PaneState};

use super::drawer::Drawer;
use super::sidebar_width;
use crate::State;
use crate::prefs::Prefs;

pub struct Shell {
    /// The session list over the conversation, on a narrow window.
    pub drawer: Drawer,
    /// The sidebar as this window shows it, and the width the person left it at, which a small window holds it
    /// under and a big one gives back.
    pub sidebar: PaneState,
    pub wanted: f32,
    /// Whether the sidebar is folded to its rail, from a window wide enough to show it.
    pub collapsed: bool,
    /// The window has the keyboard focus: what "looking" means for marking a session seen.
    pub focused: bool,
    /// The settings sheet is open; what it holds is a later step.
    pub settings: bool,
    /// The menu under the status bar's state, listing the sessions at work.
    pub working: MenuState,
}

impl Shell {
    pub fn new(prefs: &Prefs) -> Self {
        Self {
            drawer: Drawer::new(),
            sidebar: sidebar_width::pane(prefs.sidebar_width()),
            wanted: sidebar_width::pane(prefs.sidebar_width()).width(),
            collapsed: prefs.sidebar_collapsed(),
            focused: true,
            settings: false,
            working: MenuState::default(),
        }
    }
}

/// Folds the sidebar to its rail or opens it again, and keeps the choice for the next run.
pub fn set_collapsed(s: &mut State, collapsed: bool) {
    s.shell.collapsed = collapsed;
    s.prefs.set_sidebar_collapsed(collapsed);
}
