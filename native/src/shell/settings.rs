//! Settings, a sheet from the right edge over the app (web's `settings.tsx`): its header and close, and what it
//! holds (`settings/`: `content.rs` and the dialogs behind its buttons). Escape or a press outside closes it,
//! as `modal` has it.

mod appearance;
mod content;
mod extensions;
mod extensions_dialog;
mod server;
mod state;
#[cfg(test)]
mod tests;

use rune::{Cx, El, col, el, row, text};

use crate::State;
use crate::theme::{SM, Theme, text as type_, text::medium};
use crate::ui::icon_button::{self, ICON_SM};
use crate::ui::icons::X;

pub use extensions::{loaded as extensions_loaded, read as read_extensions};
pub use server::{shown as server_shown, typed_for_scene as server_typed};
pub use state::Settings;

/// Web's `sm:w-[360px]`; under `sm` the sheet is the whole window.
const WIDTH: f32 = 360.0;

/// Opens the sheet; what it shows of the server is asked again, as web's sheet is mounted anew each time.
pub fn open(s: &mut State) {
    s.shell.settings = true;
    extensions::read(s);
    server::opened(s);
}

/// The sheet and the dialogs over it.
pub fn view(s: &State, cx: &Cx<State>) -> Vec<El> {
    sheet(s, cx)
        .into_iter()
        .chain(extensions_dialog::view(s, cx))
        .chain(appearance::view(s, cx))
        .collect()
}

fn sheet(s: &State, cx: &Cx<State>) -> Option<El> {
    if !s.shell.settings {
        return None;
    }
    let t = &s.theme;
    let narrow = cx.window_size().0 < SM;
    let [top, right, bottom, left] = cx.safe_area();
    // The addresses are typed in the sheet: on a phone it ends above the keyboard.
    let bottom = bottom.max(cx.keyboard_inset());
    let sheet = col()
        .key("settings-sheet")
        .role("dialog")
        .label("Settings")
        .h_full()
        .w(if narrow { cx.window_size().0 } else { WIDTH })
        .fill(t.panel)
        .border_sides([0.0, 0.0, 0.0, 1.0], t.edge_soft)
        .child(header(t))
        .child(content::view(s))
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
