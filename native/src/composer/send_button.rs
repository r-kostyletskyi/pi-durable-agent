//! Send, and while a run is going, the choice of how: steer, queue or interrupt (web's
//! `toolbar/send-button.tsx`), as `rune-kit`'s `Menu` where web hand-builds a dropdown.

use rune::{El, el, icon, row, text};
use rune_kit::{Menu, MenuCheckPlacement, MenuItem, Placement};

use super::send_modes::{MODES, SendMode};
use crate::State;
use crate::theme::{text as type_, text::medium};
use crate::ui::icons::{ARROW_UP, CHEVRON_DOWN};

/// Web's `size-7`: the square of an icon button, and the height of the send button.
pub const SQUARE: f32 = 28.0;
/// The menu's width, web's `w-64`.
const MENU_WIDTH: f32 = 256.0;

/// The button, and beside it the chevron that opens the menu of modes while a run is going. The menu's
/// layer goes to `layer`.
pub fn view(s: &State, busy: bool, disabled: bool, layer: &mut Vec<El>) -> El {
    let t = &s.theme;
    let mode = s.mode;
    let label = if busy { mode.label() } else { "Send" };
    let press = el()
        .key("send")
        .role("button")
        .label(label)
        .help(label)
        .h(SQUARE)
        .center()
        .fill(t.accent)
        // Web keeps the caret in the field (and a phone's keyboard up) when Send is pressed.
        .preserve_focus_on_press(true)
        .focusable(true)
        .press_on_return()
        .child(
            row()
                .gap(4.0)
                .center_y()
                .child(icon(&ARROW_UP, 16.0).color(t.on_accent))
                .children(busy.then(|| {
                    text(label)
                        .font(medium(type_::INTERFACE))
                        .color(t.on_accent)
                })),
        );
    // Web's disabled button: dimmed, with no press and no hover.
    let press = if disabled {
        press.disabled(true).opacity(0.4)
    } else {
        press.hover_fill(t.accent.alpha(0.9)).on_press(super::send)
    };
    let press = if busy {
        press.pl(8.0).pr(6.0)
    } else {
        press.w(SQUARE)
    };
    let chevron = busy.then(|| menu(s, layer));
    row().child(press).children(chevron)
}

fn menu(s: &State, layer: &mut Vec<El>) -> El {
    let t = &s.theme;
    let trigger = el()
        .key("modes")
        .role("button")
        .label("How to send")
        .help("How to send")
        .w(24.0)
        .h(SQUARE)
        .center()
        .fill(t.accent)
        .border_sides([0.0, 0.0, 0.0, 1.0], t.on_accent.alpha(0.3))
        .focusable(true)
        .keyboard_focus_only()
        .hover_fill(t.accent.alpha(0.9))
        .child(icon(&CHEVRON_DOWN, 14.0).color(t.on_accent));
    let menu = MODES.into_iter().fold(
        Menu::new("modes-menu")
            .label("How to send")
            .trigger(trigger)
            .open_state(&s.modes_menu, |s: &mut State| &mut s.modes_menu)
            .placement(Placement::TopEnd)
            .gutter(6.0)
            .min_width(MENU_WIDTH)
            // The mode belongs to the message being typed: the caret goes back where it was.
            .focus_return("draft")
            // Web's check column sits before the labels.
            .check_placement(MenuCheckPlacement::Leading)
            .padding(4.0)
            .surface_fill(t.panel)
            .inner_border(1.0)
            .border_color(t.edge_soft)
            .selected_fill(t.raised)
            .check_color(t.accent),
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
