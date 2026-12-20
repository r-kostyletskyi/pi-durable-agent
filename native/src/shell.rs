//! The frame every screen draws into, laid out as `web/src/app.tsx` does: the session list beside
//! the conversation on a wide window, and over it as a drawer on a narrow one.

mod conversation;
mod sidebar;

use rune::{Cx, El, Transition, col, el, row};

use crate::transcript::selection_quote;
use crate::ui::lightbox;
use crate::{State, composer};

/// Web's `lg` breakpoint: from this width on the sidebar stays beside the conversation.
const WIDE: f32 = 1024.0;

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let t = &s.theme;
    let wide = cx.window_size().0 >= WIDE;
    let [top, right, bottom, left] = cx.safe_area();
    // The software keyboard covers the bottom: the composer rides above it.
    let bottom = bottom.max(cx.keyboard_inset());
    // On macOS the content runs under the titlebar: whatever header sits at the window's leading
    // edge starts after the traffic lights.
    let lights = cx.titlebar_inset();
    let frame = if wide {
        row()
            .w_full()
            .h_full()
            .child(sidebar::view(s, lights, sidebar::WIDTH, true))
            .child(conversation::view(s, cx, false, 0.0))
    } else {
        row()
            .w_full()
            .h_full()
            .child(conversation::view(s, cx, true, lights))
    };
    let drawer = (!wide && s.drawer).then(|| {
        el().key("drawer")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .fill(t.sunken.alpha(0.7))
            .child(
                sidebar::view(s, lights, sidebar::DRAWER_WIDTH, false)
                    .transition(Transition::slide())
                    .modal(true, |s: &mut State| s.drawer = false),
            )
    });
    col()
        .w_full()
        .h_full()
        .pt(top)
        .pr(right)
        .pb(bottom)
        .pl(left)
        .fill(t.sunken)
        // Files dropped anywhere in the window join the open conversation, as web's window-wide drop does.
        .on_drop_files(|s: &mut State, files, _| composer::dropped(s, files.to_vec()))
        .on_drop_hover(|s: &mut State, over, _| s.dropping = over)
        .child(frame)
        .children(drawer)
        .children(selection_quote::bar(s, cx))
        .children(composer::model_dialog(s, cx))
        .children(composer::drop_overlay(s))
        .children(composer::notice::view(s, cx.window_size().0, bottom))
        .children(lightbox::layer(s, cx))
}
