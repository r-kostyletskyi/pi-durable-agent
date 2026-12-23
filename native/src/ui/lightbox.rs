//! One picture as big as the window allows (web's `ui/lightbox.tsx`): the wheel or a pinch zooms it, a
//! drag moves it, a double click puts it back whole, Escape closes it. With several, arrows and
//! ArrowLeft/ArrowRight step between them, without wrapping. The zoom, the bar and the close are
//! `rune-kit`'s `Preview`, over a scrim as web's dialog overlay. Not as web draws it: the picture sits
//! straight on the scrim, with the rounded corners `Preview` gives it, where web frames it in a square
//! panel-filled dialog; `Preview` has no setting for either.

use rune::{Cx, El, Key, KeyEvent, Tx, col, el, icon, row, text};
use rune_kit::{ImageZoom, Preview};

use super::icons::CHEVRON_RIGHT;
use crate::State;
use crate::images::{Size, Source};
use crate::theme::text as type_;

/// Narrower than this, the viewer's bar leaves the picture's name out.
const NAME_FROM: f32 = 600.0;

/// A picture in the viewer: where it is, and what to call it.
#[derive(Debug, Clone, PartialEq)]
pub struct Shot {
    pub source: Source,
    pub name: String,
}

pub struct Lightbox {
    pub shots: Vec<Shot>,
    pub index: usize,
    /// Whether the picture shown had its size when the viewer last drew: the size is what it fits to.
    seen_sized: bool,
}

/// Whether the picture on show has just got its size, which the viewer must draw again to use.
pub fn sized(s: &mut State) -> bool {
    let Some(lightbox) = &s.lightbox else {
        return false;
    };
    let Some(shot) = lightbox.shots.get(lightbox.index) else {
        return false;
    };
    let known = s
        .images
        .get(&s.servers, &shot.source, Size::Full)
        .size()
        .is_some();
    let Some(lightbox) = s.lightbox.as_mut() else {
        return false;
    };
    let changed = lightbox.seen_sized != known;
    lightbox.seen_sized = known;
    changed
}

/// Opens the viewer on the `index`th of `shots`, whole.
pub fn open(s: &mut State, shots: Vec<Shot>, index: usize) {
    s.zoom = ImageZoom::new();
    s.lightbox = Some(Lightbox {
        shots,
        index,
        seen_sized: false,
    });
}

/// Steps to the neighbour: not past either end, and a new picture starts whole.
fn step(s: &mut State, by: isize) {
    let Some(lightbox) = s.lightbox.as_mut() else {
        return;
    };
    let next = lightbox
        .index
        .checked_add_signed(by)
        .filter(|next| *next < lightbox.shots.len());
    if let Some(next) = next {
        lightbox.index = next;
        lightbox.seen_sized = false;
        s.zoom = ImageZoom::new();
    }
}

fn keys(s: &mut State, event: &KeyEvent, _: &mut Tx) -> bool {
    let by = match event.key {
        Key::Right => 1,
        Key::Left => -1,
        _ => return false,
    };
    if event.mods.alt || event.mods.ctrl || event.mods.cmd {
        return false;
    }
    step(s, by);
    true
}

/// The viewer, over the whole window, while a picture is open.
pub fn layer(s: &State, cx: &Cx<State>) -> Option<El> {
    let t = &s.theme;
    let lightbox = s.lightbox.as_ref()?;
    let shot = lightbox.shots.get(lightbox.index)?;
    let image = s.images.get(&s.servers, &shot.source, Size::Full);
    // Until it has arrived the picture has no size to fit: only its name and the way out show.
    let natural = image
        .size()
        .map_or([1.0, 1.0], |[w, h]| [w as f32, h as f32]);
    let many = lightbox.shots.len() > 1;
    let arrow = |key: &'static str, label: &'static str, by: isize, turn: f32, off: bool| {
        el().key(key)
            .role("button")
            .label(label)
            .help(label)
            .w(28.0)
            .h(28.0)
            .center()
            .opacity(if off { 0.3 } else { 1.0 })
            .hover_fill(t.raised)
            .focusable(true)
            .press_on_return()
            .on_press(move |s: &mut State| step(s, by))
            .child(
                icon(&CHEVRON_RIGHT, 16.0)
                    .color(t.muted)
                    .icon_rotation(turn),
            )
    };
    let caption = row()
        .gap(6.0)
        .center_y()
        .children(many.then(|| {
            row()
                .gap(2.0)
                .child(arrow(
                    "lightbox-previous",
                    "Previous photo",
                    -1,
                    std::f32::consts::PI,
                    lightbox.index == 0,
                ))
                .child(arrow(
                    "lightbox-next",
                    "Next photo",
                    1,
                    0.0,
                    lightbox.index + 1 == lightbox.shots.len(),
                ))
        }))
        // On a phone the bar has room for the arrows and the count, not for a file's name.
        .children((cx.window_size().0 >= NAME_FROM).then(|| {
            text(shot.name.clone())
                .font(type_::CODE)
                .color(t.muted)
                .truncate()
                .max_w(320.0)
        }))
        .children(many.then(|| {
            text(format!("{} / {}", lightbox.index + 1, lightbox.shots.len()))
                .font(type_::CODE)
                .color(t.muted)
        }));
    let picture = el().pixels(image.pixels());
    Some(
        Preview::new(|s: &mut State| &mut s.zoom, natural, picture)
            .label(shot.name.clone())
            .leading(caption)
            // The kit's default `layer_01` is derived from the accent, not a role: web's dialog is `bg-panel`.
            .bar_fill(t.panel)
            .on_key(keys)
            .on_close(|s: &mut State, _| s.lightbox = None)
            .build(
                &s.zoom,
                t.kit(),
                [cx.window_size().0, cx.window_size().1],
                false,
            ),
    )
    .map(|layer| {
        // The scrim is the app's: `Preview` draws only the picture and its bar.
        col()
            .key("lightbox")
            .w_full()
            .h_full()
            .absolute(0.0, 0.0)
            .fill(t.sunken.alpha(0.7))
            .child(layer)
    })
}
