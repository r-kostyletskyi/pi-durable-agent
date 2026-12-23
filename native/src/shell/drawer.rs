//! The session list over the conversation on a narrow window (web's `<SheetContent side="full">`). It follows a
//! finger in from the left edge and back out, and springs open or shut from where the finger lets go. rune-kit's
//! `DrawerState` decides open or shut from the travel and the speed; the panel is drawn here, because kit's `Drawer`
//! wraps its body in a scroll of its own, which the list's own scroll cannot live in, and paints its own surface.

use rune::{Anim, Cx, Drag, El, Live, Phase, SwipeEdge, Transition, Tx, el};
use rune_kit::{DrawerConfig, DrawerEvent, DrawerState};

use crate::State;

/// A swipe counts only from this close to the left edge, so code blocks and tables keep their own horizontal scroll.
pub const EDGE: f32 = 32.0;

pub struct Drawer {
    state: DrawerState,
    /// Where the panel is drawn, from its open place, and how much of the scrim shows: set at once while a finger
    /// moves them, and on a spring after it lets go.
    offset: Live<[f32; 2]>,
    scrim: Live<f32>,
    /// It came in under a finger, which already placed it: it mounts where it is instead of sliding in.
    swiped: bool,
}

impl Drawer {
    pub fn new() -> Self {
        Self {
            state: DrawerState::with_config(DrawerConfig {
                edge: SwipeEdge::Left,
                // The whole window, as web's sheet is.
                width: f32::MAX,
                max_fraction: 1.0,
                edge_width: EDGE,
                ..DrawerConfig::default()
            }),
            offset: Live::new([0.0, 0.0]),
            scrim: Live::new(0.0),
            swiped: false,
        }
    }

    pub fn is_open(&self) -> bool {
        self.state.is_open()
    }

    /// Opens or closes it without a finger: it slides in or out on its own.
    pub fn open(&mut self) {
        self.swiped = false;
        // At rest open: the slide in is the panel's entrance.
        self.offset.snap([0.0, 0.0]);
        self.scrim.snap(1.0);
        let _ = self.state.open();
    }

    pub fn close(&mut self) {
        self.swiped = false;
        let _ = self.state.close();
    }
}

/// Lets a finger from the left edge pull the closed drawer in. Kept while it is being pulled, as the handler going
/// away would cancel the swipe.
pub fn edge_swipe(s: &State, root: El, width: f32) -> El {
    if s.shell.drawer.is_open() {
        return root;
    }
    root.on_edge_drag(SwipeEdge::Left, EDGE, move |s: &mut State, drag, tx| {
        dragged(s, drag, tx, true, width);
    })
}

/// The scrim and the panel holding `panel`, while the drawer is open or being dragged.
pub fn layer(s: &State, cx: &Cx<State>, width: f32, panel: El) -> Vec<El> {
    let drawer = &s.shell.drawer;
    let closed = -width;
    if !drawer.state.is_visible() {
        return Vec::new();
    }
    let anim: Anim = if cx.is_reduced_motion() {
        Anim::INSTANT
    } else {
        s.theme.kit().motion.disclosure.into()
    };
    // A swiped-in panel is already where the finger put it; one opened by a button slides in. Either slides out.
    let (enter, scrim_enter) = if drawer.swiped || drawer.state.is_dragging() {
        (Transition::identity(), Transition::identity())
    } else {
        (Transition::offset(closed, 0.0), Transition::opacity())
    };
    let mut panel = panel
        .live_offset(drawer.offset.smooth_with(anim))
        .transition(Transition::asymmetric(
            enter,
            Transition::offset(closed, 0.0),
        ))
        .transition_motion(anim, anim);
    if drawer.is_open() {
        panel = panel
            .touch_drag_axis(true)
            .claims_drag_axis(true)
            .on_drag(move |s: &mut State, drag, tx| dragged(s, drag, tx, false, width))
            .modal(true, |s: &mut State| s.shell.drawer.close());
    }
    let scrim = el()
        .key("drawer-scrim")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(s.theme.kit().c.scrim)
        .live_opacity(drawer.scrim.smooth_with(anim))
        .a11y_hidden()
        .transition(Transition::asymmetric(scrim_enter, Transition::opacity()))
        .transition_motion(anim, anim);
    vec![scrim, panel]
}

/// One step of a finger pulling the drawer open (`opening`) or pushing it shut, `width` points wide.
fn dragged(s: &mut State, drag: &mut Drag, tx: &mut Tx, opening: bool, width: f32) {
    let drawer = &mut s.shell.drawer;
    let now = tx.clock();
    match drag.phase {
        Phase::Down => {
            if opening == drawer.state.is_open() {
                return;
            }
            let _ = drawer.state.step(DrawerEvent::DragStart { opening, now });
            drawer.swiped |= opening;
            drawer
                .offset
                .snap([drawer.state.visual_offset_x(width), 0.0]);
            drawer.scrim.snap(drawer.state.scrim_opacity());
            // Opening mounts the panel: that one needs the view.
            if !opening {
                tx.live_only();
            }
        }
        Phase::Move => {
            if drawer.state.is_dragging() {
                let _ = drawer.state.step(DrawerEvent::DragMove {
                    dx: drag.dx,
                    panel_width: width,
                    now,
                });
                drawer
                    .offset
                    .snap([drawer.state.visual_offset_x(width), 0.0]);
                drawer.scrim.snap(drawer.state.scrim_opacity());
            }
            tx.live_only();
        }
        Phase::Up => {
            let event = if drag.cancelled() {
                DrawerEvent::DragCancel
            } else {
                DrawerEvent::DragEnd {
                    dx: drag.dx,
                    panel_width: width,
                    now,
                    velocity_x: Some(drag.velocity()[0]).filter(|v| v.is_finite()),
                }
            };
            let _ = drawer.state.step(event);
            let open = drawer.is_open();
            if !open {
                drawer.swiped = false;
            }
            drawer.offset.set_with_velocity(
                [if open { 0.0 } else { -width }, 0.0],
                [drawer.state.last_release_velocity(), 0.0],
            );
            drawer.scrim.set(if open { 1.0 } else { 0.0 });
        }
    }
}
