//! A ghost icon button: `rune-kit`'s `IconButton`, focusable by keyboard only so that a press does not take the
//! caret from the message.

use rune::{El, Icon};
use rune_kit::{IconButton, IconButtonVariant};

use crate::theme::Theme;

/// Web's `size-7`.
pub const ICON: f32 = 28.0;
/// Web's `size-6`.
pub const ICON_SM: f32 = 24.0;

/// A button `side` points square; the caller adds `on_press`. `on` is `Some` for a toggle (`aria-pressed`): the
/// button is then lit while it is on.
pub fn view(
    t: &Theme,
    key: &str,
    label: &str,
    mark: &'static Icon,
    side: f32,
    on: Option<bool>,
) -> El {
    build(
        t,
        IconButton::new(mark).variant(IconButtonVariant::GhostMuted),
        key,
        label,
        side,
        on,
    )
}

/// `view` on a row that lights `raised` under the pointer or while open: the button sinks to the panel under its
/// own pointer instead (web's session row, `hover:bg-panel`), so it still reads as a button on either fill.
pub fn on_raised(t: &Theme, key: &str, label: &str, mark: &'static Icon, side: f32) -> El {
    let panel = t.panel;
    let button = IconButton::new(mark)
        .variant(IconButtonVariant::GhostMuted)
        .skin_with(move |skin| skin.hover(panel).pressed(panel));
    build(t, button, key, label, side, None)
}

/// `view` for what stops a run: the kit's danger look.
pub fn danger(t: &Theme, key: &str, label: &str, mark: &'static Icon, side: f32) -> El {
    let button = IconButton::new(mark).variant(IconButtonVariant::Danger);
    build(t, button, key, label, side, None)
}

/// `view` around any `content`, a picture of its own for instance.
pub fn with(t: &Theme, key: &str, label: &str, content: El, side: f32, on: Option<bool>) -> El {
    build(
        t,
        IconButton::from_el(content).variant(IconButtonVariant::GhostMuted),
        key,
        label,
        side,
        on,
    )
}

fn build(t: &Theme, button: IconButton, key: &str, label: &str, side: f32, on: Option<bool>) -> El {
    let button = button
        .label(label)
        .help(label)
        .side(side)
        .press_on_return(true);
    match on {
        Some(on) => button.pressed(on),
        None => button,
    }
    .build(t.kit())
    .key(key)
    .keyboard_focus_only()
}
