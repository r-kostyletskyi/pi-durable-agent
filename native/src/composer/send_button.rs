//! Send, and while a run is going, the choice of how: steer, queue or interrupt (web's
//! `toolbar/send-button.tsx`), as `rune-kit`'s `Menu` where web hand-builds a dropdown.

use rune::{El, row};
use rune_kit::{ControlSize, IconButton, Menu, MenuItem, Placement};

use super::send_modes::{MODES, SendMode};
use crate::State;
use crate::theme::Theme;
use crate::ui::icons::{ARROW_UP, CHEVRON_DOWN};
use crate::ui::text_button::primary;

/// Web's `size-7`: the square of an icon button, and the height of the send button.
pub const SQUARE: f32 = 28.0;

/// An icon button in the accent, as `primary` is a text one.
fn accent(t: &Theme, icon: &'static rune::Icon) -> IconButton {
    let (fill, ink) = (t.accent, t.on_accent);
    IconButton::new(icon).skin_with(move |skin| skin.fill(fill).ink(ink).icon(ink))
}

/// The button, and beside it the chevron that opens the menu of modes while a run is going. The menu's
/// layer goes to `layer`.
pub fn view(s: &State, busy: bool, disabled: bool, layer: &mut Vec<El>) -> El {
    let t = &s.theme;
    let label = if busy { s.mode.label() } else { "Send" };
    let send = if busy {
        primary(t, label)
            .help(label)
            .control_size(ControlSize::Large)
            .icon(&ARROW_UP)
            .disabled(disabled)
            .on_press(super::send)
            .build(t.kit())
    } else {
        accent(t, &ARROW_UP)
            .label(label)
            .help(label)
            .side(SQUARE)
            .disabled(disabled)
            .press_on_return(true)
            .on_press(super::send)
            .build(t.kit())
    }
    // Web keeps the caret in the field (and a phone's keyboard up) when Send is pressed.
    .preserve_focus_on_press(true)
    .key("send");
    row()
        .gap(2.0)
        .child(send)
        .children(busy.then(|| menu(s, layer)))
}

fn menu(s: &State, layer: &mut Vec<El>) -> El {
    let t = &s.theme;
    let trigger = accent(t, &CHEVRON_DOWN)
        .label("How to send")
        .help("How to send")
        .side(SQUARE)
        .build(t.kit())
        .key("modes")
        .keyboard_focus_only();
    let menu = MODES.into_iter().fold(
        Menu::new("modes-menu")
            .label("How to send")
            .trigger(trigger)
            .open_state(&s.modes_menu, |s: &mut State| &mut s.modes_menu)
            .placement(Placement::TopEnd)
            // The mode belongs to the message being typed: the caret goes back where it was.
            .focus_return("draft"),
        |menu, option| menu.item(item(option, option == s.mode)),
    );
    menu.build(t.kit(), layer)
}

fn item(option: SendMode, chosen: bool) -> MenuItem {
    MenuItem::new(option.label())
        .key(format!("mode-{}", option.label()))
        .description(option.hint())
        .radio(chosen)
        .on_select(move |s: &mut State| s.mode = option)
}
