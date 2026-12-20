//! Files and pictures as cards (web's `ui/attachments.tsx`): a picture a tool returned, and what a
//! message was sent with. A picture opens full size in the viewer.

use rune::{Color, El, SurfaceFit, el, icon, row, text};
use rune_kit::Spinner;

use super::icons::{PAPERCLIP, TRIANGLE_ALERT, X};
use super::lightbox::{self, Shot};
use crate::State;
use crate::composer::attachments::{Pending, Upload};
use crate::images::{Size, Source, THUMB};
use crate::protocol::ClientAttachment;
use crate::theme::{Theme, text as type_};

/// What a card does when it is pressed.
type Opens = Box<dyn Fn(&mut State, &mut rune::Tx)>;

/// One card, made of what it shows.
struct Card<'a> {
    key: String,
    media: El,
    name: &'a str,
    /// What else is known under the name.
    note: Option<String>,
    /// Makes the card one button.
    open: Option<Opens>,
    /// The composer's: a button that takes the file back.
    remove: Option<Opens>,
    /// The note is the error's, and the card's rule too.
    failed: bool,
}

/// One card: a square for the picture or a clip, then the name and, under it, what else is known.
fn chip(t: &Theme, card: Card) -> El {
    let Card {
        key,
        media,
        name,
        note,
        open,
        remove,
        failed,
    } = card;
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
                .color(if failed { t.danger } else { t.faint })
                .truncate()
                .max_w(160.0)
        }));
    let remove = remove.map(|remove| {
        el().key(format!("{key}/remove"))
            .role("button")
            .label(format!("Remove {name}"))
            .help("Remove")
            .w(20.0)
            .h(20.0)
            .center()
            .hover_fill(t.edge_soft)
            .focusable(true)
            .keyboard_focus_only()
            .press_on_return()
            .on_press(move |s: &mut State, tx: &mut rune::Tx| remove(s, tx))
            .child(icon(&X, 12.0).color(t.muted))
    });
    let card = row()
        .key(key)
        .max_w_frac(1.0)
        .gap(6.0)
        .padding(4.0)
        .center_y()
        .fill(t.raised)
        .border(1.0, if failed { t.danger } else { t.edge_soft })
        .border_layout()
        .child(media)
        .child(body)
        .children(remove);
    match open {
        Some(open) => card
            .role("button")
            .label(format!("Preview {name}"))
            .help("Preview")
            .hover_fill(t.edge_soft)
            .focusable(true)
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
                Card {
                    key: format!("{scope}/{}", shot_id(&shot.source)),
                    media: thumb(s, &shot.source),
                    name: &shot.name,
                    note: None,
                    open: Some(opens(shots.to_vec(), shot.source.clone())),
                    remove: None,
                    failed: false,
                },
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
                Card {
                    key: format!("{scope}/{}", file.path),
                    media,
                    name: &file.name,
                    note: Some(size(file.size)),
                    open,
                    remove: None,
                    failed: false,
                },
            )
        }))
}

/// The composer's row: a card per file waiting to go, each one to take back. It shows at once as uploading
/// (a spinner over the clip), becomes a picture once the server has it, and says so when the upload failed.
pub fn pending(s: &State, session: u64) -> Option<El> {
    let t = &s.theme;
    let files = s.files.of(session);
    // A picture opens in the viewer once it is up, among the other pictures waiting.
    let shots: Vec<Shot> = files
        .iter()
        .filter_map(|file| match (&file.upload, file.image) {
            (Upload::Done { path }, true) => Some(Shot {
                source: Source::Upload { path: path.clone() },
                name: file.name.clone(),
            }),
            _ => None,
        })
        .collect();
    (!files.is_empty()).then(|| {
        row()
            .key("pending")
            .w_full()
            .gap(6.0)
            .flex_wrap()
            .children(files.iter().map(|file| {
                let (media, note, open, failed) = pending_parts(s, file, &shots);
                let key = file.key;
                chip(
                    t,
                    Card {
                        key: format!("pending-{key}"),
                        media,
                        name: &file.name,
                        note: Some(note),
                        open,
                        remove: Some(Box::new(move |s: &mut State, _| {
                            if let Some(session) = s.current {
                                s.files.remove(session, &[key]);
                            }
                        })),
                        failed,
                    },
                )
            }))
    })
}

/// The picture or mark, the note under the name, what a press opens, and whether the upload failed.
fn pending_parts(s: &State, file: &Pending, shots: &[Shot]) -> (El, String, Option<Opens>, bool) {
    let t = &s.theme;
    let clip = |ink: Color| icon(&PAPERCLIP, 14.0).color(ink);
    match &file.upload {
        Upload::Uploading => (
            el().w(THUMB).h(THUMB).center().child(clip(t.muted)).child(
                Spinner::new()
                    .size(16.0)
                    .color(t.ink)
                    .build(t.kit())
                    .absolute(6.0, 6.0),
            ),
            "Uploading…".to_owned(),
            None,
            false,
        ),
        Upload::Failed(failure) => (
            icon(&TRIANGLE_ALERT, 14.0).color(t.danger),
            failure.note().to_owned(),
            None,
            true,
        ),
        Upload::Done { path } if file.image => {
            let source = Source::Upload { path: path.clone() };
            (
                thumb(s, &source),
                size(file.size as f64),
                Some(opens(shots.to_vec(), source)),
                false,
            )
        }
        Upload::Done { .. } => (clip(t.muted), size(file.size as f64), None, false),
    }
}
