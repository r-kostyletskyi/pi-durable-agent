//! Settings, a sheet from the right edge over the app (web's `settings.tsx`): its header and close, for the
//! later step that fills it. Escape or a press outside closes it, as `modal` has it.

use rune::{Cx, El, col, el, row, text};

use crate::State;
use crate::theme::{SM, Theme, text as type_, text::medium};
use crate::ui::icon_button::{self, ICON_SM};
use crate::ui::icons::X;

/// Web's `sm:w-[360px]`; under `sm` the sheet is the whole window.
const WIDTH: f32 = 360.0;

pub fn view(s: &State, cx: &Cx<State>) -> Option<El> {
    if !s.shell.settings {
        return None;
    }
    let t = &s.theme;
    let narrow = cx.window_size().0 < SM;
    let [top, right, bottom, left] = cx.safe_area();
    let sheet = col()
        .key("settings-sheet")
        .role("dialog")
        .label("Settings")
        .h_full()
        .w(if narrow { cx.window_size().0 } else { WIDTH })
        .fill(t.panel)
        .border_sides([0.0, 0.0, 0.0, 1.0], t.edge_soft)
        .child(header(t))
        // The gear is outside the sheet, so the keyboard goes back to it.
        .focus_return("settings")
        .modal(true, |s: &mut State| s.shell.settings = false);
    Some(
        row()
            .key("settings-layer")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .justify_end()
            // Over the whole window, the safe area included; the sheet is the window below `sm`.
            .fill(if narrow { t.panel } else { t.sunken.alpha(0.7) })
            .pt(top)
            .pr(right)
            .pb(bottom)
            .pl(left)
            .child(sheet),
    )
}

/// Web's `PaneHeader`: the title, and the close on the right.
fn header(t: &Theme) -> El {
    row()
        .w_full()
        .px(12.0)
        .py(10.0)
        .gap(12.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.edge_soft)
        .child(
            text("Settings")
                .font(medium(type_::INTERFACE))
                .color(t.ink)
                .max_lines(1),
        )
        .child(el().grow(1.0))
        .child(
            icon_button::view(t, "settings-close", "Close", &X, ICON_SM, None)
                .on_press(|s: &mut State| s.shell.settings = false),
        )
}
