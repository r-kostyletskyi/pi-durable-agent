//! The Appearance dialog (web's `appearance/`): the flavour as a grid of cards each drawn in its own colours, the
//! width of the conversation, and how a diff is laid out. Each applies at once and is kept in the prefs.

use rune::{Cx, El, GridTrack, Shadow, Tx, col, el, row, text};
use rune_kit::SegmentedControl;

use crate::State;
use crate::diff::DiffLayout;
use crate::theme::{Flavour, SM, Theme, text as type_};
use crate::ui::dialog::{self, Spec};
use crate::ui::diff::follow_width;
use crate::width::Width;

/// Web's `sm:max-w-lg`.
const WIDTH: f32 = 512.0;

pub fn open(s: &mut State) {
    s.settings.appearance = true;
}

fn close(s: &mut State) {
    s.settings.appearance = false;
}

/// Puts the flavour on everything at once: the theme every view reads, and the window's own chrome.
pub fn set_flavour(s: &mut State, tx: &mut Tx, flavour: Flavour) {
    if s.theme.flavour == flavour {
        return;
    }
    s.theme = Theme::new(flavour);
    s.prefs.set_flavour(flavour);
    tx.set_color_scheme(flavour.color_scheme());
}

pub fn set_width(s: &mut State, width: Width) {
    s.width = width;
    s.prefs.set_width(width);
    // A diff card is as wide as the column, and so is split or one column by it.
    follow_width(s);
}

pub fn set_diff_layout(s: &mut State, layout: DiffLayout) {
    s.diff_layout = layout;
    s.prefs.set_diff_layout(layout);
    follow_width(s);
}

pub fn view(s: &State, cx: &Cx<State>) -> Option<El> {
    if !s.settings.appearance {
        return None;
    }
    let t = &s.theme;
    let narrow = cx.window_size().0 < SM;
    let body = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(if narrow {
            // The whole window: the cards scroll above the two settings.
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(rune::ScrollSpec::default())
                .child(flavours(s, 2))
        } else {
            // A card as tall as what it holds: nothing for a scroll to give room to.
            flavours(s, 4)
        })
        .child(setting(
            t,
            "Width",
            "Wide screens: how much room the conversation takes.",
            SegmentedControl::new(
                &["Comfortable", "Wide", "Full"],
                Width::ALL.iter().position(|width| *width == s.width),
            )
            .key("width")
            .label("Width")
            .fit()
            .on_pick(|s: &mut State, at: usize, _: &mut Tx| {
                if let Some(width) = Width::ALL.get(at) {
                    set_width(s, *width);
                }
            })
            .build(t.kit()),
        ))
        .child(setting(
            t,
            "Diffs",
            "Tool edits and diff previews: one column, or the old file beside the new.",
            SegmentedControl::new(
                &["Unified", "Side by side"],
                DiffLayout::ALL
                    .iter()
                    .position(|layout| *layout == s.diff_layout),
            )
            .key("diff-layout")
            .label("Diffs")
            .fit()
            .on_pick(|s: &mut State, at: usize, _: &mut Tx| {
                if let Some(layout) = DiffLayout::ALL.get(at) {
                    set_diff_layout(s, *layout);
                }
            })
            .build(t.kit()),
        ));
    Some(dialog::layer(
        s,
        cx,
        &Spec {
            key: "appearance-dialog",
            title: "Appearance",
            description: "Pick a theme, a chat width and a diff layout. They apply at once.",
            heading: false,
            width: WIDTH,
            height: None,
            focus_return: "settings-appearance",
        },
        body,
        None,
        close,
    ))
}

/// Web's `SettingRow`: a name and a line of help, and the choices beside them.
fn setting(t: &Theme, title: &str, help: &str, choices: El) -> El {
    row()
        .w_full()
        .gap(12.0)
        .padding(12.0)
        .center_y()
        .justify_between()
        .border_sides([1.0, 0.0, 0.0, 0.0], t.edge_soft)
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .child(text(title.to_owned()).font(type_::INTERFACE).color(t.ink))
                .child(
                    text(help.to_owned())
                        .wrap()
                        .font(type_::META)
                        .color(t.faint),
                ),
        )
        .child(choices)
}

/// The cards, `columns` to a row.
fn flavours(s: &State, columns: usize) -> El {
    let cards = Flavour::ALL
        .iter()
        .map(|flavour| card(&s.theme, *flavour, *flavour == s.theme.flavour));
    el().key("flavours")
        .role("radiogroup")
        .label("Theme")
        .w_full()
        .padding(12.0)
        .gap(12.0)
        .grid_columns(&vec![GridTrack::fr(1.0); columns])
        .focus_group()
        .focus_follows()
        .children(cards)
}

/// A tiny app drawn in `p`'s own colours (web's `Preview`), its name, and six dots.
fn card(t: &Theme, flavour: Flavour, chosen: bool) -> El {
    let p = Theme::new(flavour);
    let bar = |width: f32, height: f32, fill| el().w_frac(width).h(height).fill(fill);
    let preview = row()
        .w_full()
        .h(64.0)
        .gap(4.0)
        .fill(p.canvas)
        .border(1.0, p.edge_soft)
        .clip_rounded(0.0)
        .child(el().w_frac(0.25).h_full().fill(p.sunken))
        .child(
            col()
                .grow(1.0)
                .justify_center()
                .gap(6.0)
                .padding(6.0)
                .child(bar(0.8, 4.0, p.ink))
                .child(bar(0.6, 4.0, p.muted))
                .child(bar(0.33, 8.0, p.accent)),
        );
    let dots = row().gap(4.0).children(
        [p.danger, p.warn, p.ok, p.spark, p.info, p.accent]
            .into_iter()
            .map(|fill| el().w(12.0).h(12.0).fill(fill)),
    );
    let name = flavour.name();
    let mut title = name.to_owned();
    title[..1].make_ascii_uppercase();
    let card = col()
        .key(format!("flavour/{name}"))
        .role("radio")
        .label(title.clone())
        .checked(chosen)
        .focusable(true)
        .keyboard_focus_only()
        .press_on_return()
        .gap(8.0)
        .padding(8.0)
        .fill(t.raised)
        .border(1.0, t.edge_soft)
        .focus_ring(2.0, 2.0, t.accent)
        .on_press(move |s: &mut State, tx: &mut Tx| set_flavour(s, tx, flavour))
        .child(preview)
        .child(text(title).font(type_::INTERFACE).color(t.ink))
        .child(dots);
    if chosen {
        // The keyboard starts on the card in force, as web's dialog focuses its checked radio.
        let card = card.autofocus();
        // An accent ring inside the card's own border, as web's `inset-ring-2`.
        card.box_shadow(Shadow {
            spread: 2.0,
            color: t.accent,
            inset: true,
            ..Shadow::default()
        })
    } else {
        card
    }
}
