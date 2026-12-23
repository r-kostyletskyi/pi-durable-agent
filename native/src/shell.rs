//! The frame every screen draws into, laid out as `web/src/app.tsx` does: the session list beside the
//! conversation on a wide window (`rune-kit`'s `SplitView`, which resizes it), and over it as a drawer on a
//! narrow one, the status bar under both, and the home page where no session is open.

pub mod alert;
mod conversation;
mod drawer;
pub mod folder_picker;
mod home;
pub mod sessions;
mod sessions_status;
pub mod settings;
mod sidebar;
mod sidebar_header;
mod sidebar_width;
mod state;
mod status_bar;
#[cfg(test)]
mod tests;

use rune::{Cx, El, col, el, row};
use rune_kit::SplitView;

use crate::State;
use crate::composer;
use crate::theme::LG;
use crate::transcript::selection_quote;
use crate::ui::lightbox;
use sidebar_header::Place;

pub use sessions::{Sessions, check_seen, read_layout};
pub use settings::Settings;
pub use state::Shell;

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let touch = cx.touch_controls();
    let t = &s.theme;
    // Web's `focus-visible:ring-2 ring-accent`, in place of the platform's blue.
    cx.focus_ring(2.0, 0.0, t.accent);
    let window = cx.window_size().0;
    let wide = window >= LG;
    let [top, right, mut bottom, left] = cx.safe_area();
    // A tablet's home indicator is a thin line under the status bar's middle: the bar takes its band.
    let mut keyboard = cx.keyboard_inset();
    if wide && touch {
        bottom = 0.0;
        // With a hardware keyboard iPadOS reports its suggestion bar, a few dozen points, as a keyboard; the
        // software one is over 250.
        if keyboard < 100.0 {
            keyboard = 0.0;
        }
    }
    // The software keyboard covers the bottom: the composer rides above it.
    let bottom = bottom.max(keyboard);
    // On macOS the content runs under the titlebar: whatever header sits at the window's leading
    // edge starts after the traffic lights.
    let lights = cx.titlebar_inset();
    let frame = if wide {
        split(s, cx, window, lights)
    } else {
        conversation::view(s, cx, true, lights)
    };
    // Web's `<SheetContent side="full">`: the whole window below `lg`, the status bar under it too. A layer
    // is placed in the window, not in the root's padding, so the safe area is padded here.
    let drawer = if wide {
        Vec::new()
    } else {
        let panel = el()
            .key("drawer")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .fill(t.panel)
            .pt(top)
            .pr(right)
            .pb(bottom)
            .pl(left)
            .child(sidebar::view(s, lights, window, Place::Drawer, touch));
        drawer::layer(s, cx, window, panel)
    };
    let mut root = col()
        .w_full()
        .h_full()
        .pr(right)
        .pl(left)
        .fill(t.sunken)
        // Files dropped anywhere in the window join the open conversation, as web's window-wide drop does.
        .on_drop_files(|s: &mut State, files, _| composer::dropped(s, files.to_vec()))
        .on_drop_hover(|s: &mut State, over, _| s.dropping = over)
        // What "looking" means for marking a session seen; coming back to the front reads the layout again, so a
        // change made on the phone shows on the computer.
        .on_window_focus(|s: &mut State, focused, _| {
            s.shell.focused = focused;
            if focused {
                sessions::read_layout(s);
            }
        })
        // The notch and the home indicator take the colour of the header and the status bar beside them.
        .child(el().w_full().h(top).fill(t.canvas))
        .child(col().w_full().grow(1.0).min_h(0.0).child(frame))
        .child(status_bar::view(s, window, cx.touch_controls()))
        .child(el().w_full().h(bottom).fill(t.panel));
    if !wide {
        root = drawer::edge_swipe(s, root, window);
    }
    root.children(drawer)
        .children(selection_quote::bar(s, cx))
        .children(composer::model_dialog(s, cx))
        .children(composer::drop_overlay(s))
        .children(sessions::dialogs(s))
        .children(crate::extensions::overlays(s))
        .children(folder_picker::layer(s, cx))
        .children(settings::view(s, cx))
        .children(composer::notice::view(s, window, top, bottom))
        .children(lightbox::layer(s, cx))
}

/// The wide window: the sidebar, with a grip on its edge, or its rail once folded, beside the conversation.
fn split(s: &State, cx: &mut Cx<State>, window: f32, lights: f32) -> El {
    let collapsed = s.shell.collapsed;
    // One tree either way, so folding is the pane closing on its spring rather than a jump to another layout.
    // Web draws no resize handle on the rail: the closed pane has no grip, no Tab stop and no cursor. The
    // window's own buttons are over the rail, and over the conversation's header once it is narrower than they are.
    let rail = collapsed.then(|| sidebar::rail(s, lights));
    let past_rail = if collapsed {
        (lights - sidebar_width::RAIL).max(0.0)
    } else {
        0.0
    };
    // The sidebar folding widens the conversation: it lands at its new width at once and slides, rather than
    // wrapping its text again on every frame.
    let main = conversation::view(s, cx, false, past_rail).hold_landing_width();
    let mut pane = s.shell.sidebar;
    pane.set_open(!collapsed);
    let cap = sidebar_width::cap(window);
    let split = SplitView::new(main)
        .key("shell")
        // Web has no title bar band and no toggle of its own on the frame: the header carries them.
        .titlebar(false)
        .hide_sidebar_toggle()
        .flat_main(true)
        .no_background()
        .reduced_motion(cx.is_reduced_motion())
        .grip_tab_stop(true)
        .grip_step(sidebar_width::KEY_STEP, sidebar_width::KEY_STEP)
        .grip_labels("Resize sidebar", "")
        .region_labels("Sessions", "")
        .on_sidebar_width_change(move |s: &mut State, width| sidebar_width::changed(s, width, cap));
    let mut list = sidebar::view(
        s,
        lights,
        s.shell.sidebar.width(),
        Place::Column,
        cx.touch_controls(),
    );
    // The closed pane keeps the list mounted to fade it out: nothing in it takes a press or Tab meanwhile.
    if collapsed {
        list = list.inert();
    }
    let split = split
        .sidebar(&pane, |s: &mut State| &mut s.shell.sidebar, list)
        .build(s.theme.kit());
    // A window that gets smaller brings the sidebar down with it, and a bigger one gives its width back.
    row()
        .w_full()
        .h_full()
        .children(rail)
        .on_layout_tx(|s: &mut State, rect, tx| {
            if !sidebar_width::fit(s, rect[2]) {
                tx.live_only();
            }
        })
        // The kit's frame fills its parent: the column gives it what the rail leaves. Keyed, so the rail coming
        // in before it does not remount the conversation.
        .child(
            col()
                .key("shell-frame")
                .h_full()
                .grow(1.0)
                .min_w(0.0)
                .child(split),
        )
}
