//! Files and pictures as cards (web's `ui/attachments.tsx`): a picture a tool returned, and what a
//! message was sent with. A picture opens full size in the viewer.

use rune::{El, SurfaceFit, el, icon, row, text};

use super::icons::PAPERCLIP;
use super::lightbox::{self, Shot};
use crate::State;
use crate::images::{Size, Source, THUMB};
use crate::protocol::ClientAttachment;
use crate::theme::{Theme, text as type_};

/// What a card does when it is pressed.
type Opens = Box<dyn Fn(&mut State, &mut rune::Tx)>;

/// One card: a square for the picture or a clip, then the name and, under it, what else is known.
/// `open` makes the card one button.
fn chip(
    t: &Theme,
    key: String,
    media: El,
    name: &str,
    note: Option<String>,
    open: Option<Opens>,
) -> El {
    let media = el()
        .w(THUMB)
        .h(THUMB)
        .center()
        .fill(t.sunken)
        .clip_rounded(0.0)
        .child(media);
    let body = rune::col()
        .shrink()
        .min_w(0.0)
        .child(
            text(name.to_owned())
                .font(type_::CODE)
                .color(t.ink)
                .truncate()
                .max_w(160.0),
        )
        .children(note.map(|note| {
            text(note)
                .font(type_::META)
                .color(t.faint)
                .truncate()
                .max_w(160.0)
        }));
    let card = row()
        .key(key)
        .max_w_frac(1.0)
        .gap(6.0)
        .padding(4.0)
        .center_y()
        .fill(t.raised)
        .border(1.0, t.edge_soft)
        .child(media)
        .child(body);
    match open {
        Some(open) => card
            .role("button")
            .label(format!("Preview {name}"))
            .help("Preview")
            .hover_fill(t.edge_soft)
            .press_on_return()
            .on_press(move |s: &mut State, tx: &mut rune::Tx| open(s, tx)),
        None => card,
    }
}

/// The picture as a square thumbnail, cropped to fill it.
fn thumb(s: &State, source: &Source) -> El {
    let image = s.images.get(&s.servers, source, Size::Thumb);
    el().w(THUMB)
        .h(THUMB)
        .pixels_fit(image.pixels(), SurfaceFit::Fill)
}

/// Opens the viewer on `source` among `shots`.
fn opens(shots: Vec<Shot>, source: Source) -> Opens {
    Box::new(move |s, _| {
        let at = shots
            .iter()
            .position(|shot| shot.source == source)
            .unwrap_or(0);
        lightbox::open(s, shots.clone(), at);
    })
}

/// Pictures a tool returned, as cards that open full size in the viewer. `scope` keeps their keys apart.
pub fn thumbs(s: &State, scope: &str, shots: &[Shot]) -> El {
    let t = &s.theme;
    row()
        .w_full()
        .gap(6.0)
        .flex_wrap()
        .children(shots.iter().map(|shot| {
            chip(
                t,
                format!("{scope}/{}", shot_id(&shot.source)),
                thumb(s, &shot.source),
                &shot.name,
                None,
                Some(opens(shots.to_vec(), shot.source.clone())),
            )
        }))
}

fn shot_id(source: &Source) -> String {
    match source {
        Source::Entry { entry, index, .. } => format!("{entry}-{index}"),
        Source::Upload { path } => path.clone(),
    }
}

fn size(bytes: f64) -> String {
    if bytes < 1024.0 {
        format!("{bytes} B")
    } else {
        format!("{:.1} KB", bytes / 1024.0)
    }
}

/// What a message was sent with: one card per file, a picture's opening in the viewer.
pub fn files(s: &State, scope: &str, files: &[ClientAttachment]) -> El {
    let t = &s.theme;
    let shots: Vec<Shot> = files
        .iter()
        .filter(|file| file.image)
        .map(|file| Shot {
            source: Source::Upload {
                path: file.path.clone(),
            },
            name: file.name.clone(),
        })
        .collect();
    row()
        .w_full()
        .gap(6.0)
        .flex_wrap()
        .pb(8.0)
        .children(files.iter().map(|file| {
            let source = Source::Upload {
                path: file.path.clone(),
            };
            let (media, open) = if file.image {
                (thumb(s, &source), Some(opens(shots.clone(), source)))
            } else {
                (icon(&PAPERCLIP, 14.0).color(t.muted), None)
            };
            chip(
                t,
                format!("{scope}/{}", file.path),
                media,
                &file.name,
                Some(size(file.size)),
                open,
            )
        }))
}
