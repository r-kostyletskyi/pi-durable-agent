//! Web's `DialogContent` for the settings' dialogs: `rune-kit`'s `Dialog`, the whole window on a phone and a
//! card from `sm` up, under its own header (a title, a line of help and the close button at the corner,
//! which a phone's notch must clear).

use rune::{Cx, El, col, el, icon, text};
use rune_kit::Dialog;

use crate::State;
use crate::theme::{SM, text as type_, text::medium};
use crate::ui::icons::X;

pub struct Spec<'a> {
    pub key: &'a str,
    pub title: &'a str,
    pub description: &'a str,
    /// The title in web's `text-heading`, where it is not the usual body size.
    pub heading: bool,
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
    spec: &Spec,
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
    let header = col()
        .w_full()
        .gap(2.0)
        .pl(12.0)
        .pr(40.0)
        .pt(10.0 + top)
        .pb(10.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.edge_soft)
        .child(
            text(spec.title.to_owned())
                .font(medium(if spec.heading {
                    type_::HEADING
                } else {
                    type_::INTERFACE
                }))
                .color(t.ink),
        )
        .children((!spec.description.is_empty()).then(|| {
            text(spec.description.to_owned())
                .wrap()
                .font(type_::META)
                .color(t.muted)
        }));
    let close = el()
        .key(format!("{}/close", spec.key))
        .role("button")
        .label("Close")
        .help("Close")
        .pin(None, Some(10.0 + top), Some(12.0 + right), None)
        .w(24.0)
        .h(24.0)
        .center()
        .hover_fill(t.raised)
        .focusable(true)
        .keyboard_focus_only()
        .press_on_return()
        .on_press(on_close)
        .child(icon(&X, 16.0).color(t.muted));
    let frame = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .pl(left)
        .pr(right)
        .child(header)
        .child(body);
    let mut layer = Vec::new();
    let mut dialog = Dialog::new(spec.key.to_owned(), spec.title)
        .open(true)
        .header(false)
        .width(if narrow { window_width } else { spec.width })
        .layer_margin(if narrow { 0.0 } else { 16.0 })
        .focus_return(spec.focus_return)
        .child(frame.child(close))
        .on_close(on_close);
    dialog = match (narrow, spec.height) {
        (true, _) => dialog.height((window_height - keyboard).max(0.0)),
        (false, Some(height)) => dialog.height(height.min(window_height * 0.88)),
        (false, None) => dialog.fit(),
    };
    if let Some(footer) = footer {
        dialog = dialog.footer(footer.pr(right).pb(bottom));
    }
    dialog.build(t.kit(), &mut layer);
    el().key(format!("{}/layer", spec.key))
        .absolute(0.0, 0.0)
        .w_full()
        .h((window_height - keyboard).max(0.0))
        .children(layer)
}
