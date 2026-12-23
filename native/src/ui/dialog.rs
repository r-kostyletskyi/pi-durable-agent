//! `rune-kit`'s `Dialog` on this app's window: a card from `sm` up, the whole window on a phone. The kit knows
//! nothing of a notch or a software keyboard, so on a phone the layer is moved clear of the safe area and ends
//! above the keyboard; the band above the notch is the panel's own colour.

use rune::{Cx, El, el};
use rune_kit::Dialog;

use crate::State;
use crate::theme::SM;

pub struct Spec<'a> {
    pub key: &'a str,
    pub title: &'a str,
    pub description: &'a str,
    /// Beside the close button in the header.
    pub actions: Vec<El>,
    /// The card's width and, when it has one, its height before it is held to 88% of the window.
    pub width: f32,
    pub height: Option<f32>,
    /// The button the keyboard goes back to.
    pub focus_return: &'a str,
}

/// The dialog's layer over the whole window. `body` fills what the header leaves; `footer` sits under it.
pub fn layer(
    s: &State,
    cx: &Cx<State>,
    spec: Spec,
    body: El,
    footer: Option<El>,
    on_close: fn(&mut State),
) -> El {
    let t = &s.theme;
    let (window_width, window_height) = cx.window_size();
    let narrow = window_width < SM;
    let [top, right, bottom, left] = if narrow { cx.safe_area() } else { [0.0; 4] };
    let keyboard = if narrow { cx.keyboard_inset() } else { 0.0 };
    let bottom = if keyboard > 0.0 { 0.0 } else { bottom };
    let shown = (window_height - keyboard).max(0.0);
    let (width, height) = (window_width - left - right, shown - top);
    let mut dialog = Dialog::new(spec.key, spec.title)
        .open(true)
        .header_actions(spec.actions)
        .focus_return(spec.focus_return)
        .child(body)
        .on_close(on_close);
    if !spec.description.is_empty() {
        dialog = dialog.description(spec.description);
    }
    dialog = match (narrow, spec.height) {
        (true, _) => dialog.width(width).height(height).layer_margin(0.0),
        (false, Some(card)) => dialog
            .width(spec.width)
            .height(card.min(window_height * 0.88)),
        (false, None) => dialog.width(spec.width).fit(),
    };
    if let Some(footer) = footer {
        dialog = dialog.footer(footer.pb(bottom));
    }
    let mut layer = Vec::new();
    dialog.build(t.kit(), &mut layer);
    let inside = if narrow {
        el().absolute(left, top).w(width).h(height)
    } else {
        el().absolute(0.0, 0.0).w_full().h(shown)
    };
    el().key(format!("{}/layer", spec.key))
        .absolute(0.0, 0.0)
        .w_full()
        .h(shown)
        .children((top > 0.0).then(|| el().absolute(0.0, 0.0).w_full().h(top).fill(t.panel)))
        .child(inside.children(layer))
}
