//! Web's ghost icon button (`Button variant="ghost"` at `size="icon"` or `"icon-sm"`): muted, raised under
//! the pointer, and in ink on a raised fill while what it toggles is on. Focusable, as every web button is.

use rune::{El, Icon, el, icon};

use crate::theme::Theme;

/// Web's `size-7`.
pub const ICON: f32 = 28.0;
/// Web's `size-6`.
pub const ICON_SM: f32 = 24.0;
/// The icon inside, web's `size-4`.
const MARK: f32 = 16.0;

/// A button `side` points square; the caller adds `on_press`. `on` is `Some` for a toggle (web's
/// `aria-pressed`): the button is then raised and inked while it is on.
pub fn view(
    t: &Theme,
    key: &str,
    label: &str,
    mark: &'static Icon,
    side: f32,
    on: Option<bool>,
) -> El {
    let lit = on == Some(true);
    with(
        t,
        key,
        label,
        icon(mark, MARK).color(if lit { t.ink } else { t.muted }),
        side,
        on,
    )
}

/// `view` around any `content`, a picture of its own for instance.
pub fn with(t: &Theme, key: &str, label: &str, content: El, side: f32, on: Option<bool>) -> El {
    let lit = on == Some(true);
    let button = el()
        .key(key)
        .role("button")
        .label(label)
        .help(label)
        .w(side)
        .h(side)
        .center()
        .hover_fill(t.raised)
        .focusable(true)
        .keyboard_focus_only()
        .press_on_return()
        .child(content);
    let button = if lit { button.fill(t.raised) } else { button };
    match on {
        Some(on) => button.checked(on),
        None => button,
    }
}
