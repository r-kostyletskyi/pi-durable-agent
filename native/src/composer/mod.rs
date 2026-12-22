//! The composer, as web's: Return sends (on a phone it breaks the line, as web's does with a coarse
//! pointer) and Shift+Return breaks it. While the agent works a message steers the run, queues behind it or
//! interrupts it, as the menu beside Send says, and Stop ends it. Files attach from the picker, the
//! clipboard and a drop. `/` and `@` offer commands, skills and files; `/new`, `/model` and `/compact` are run
//! rather than sent; the chip names the model and opens the picker.

pub mod attachments;
pub mod commands;
pub mod completion;
mod drafts;
mod history;
mod meta;
mod model_chip;
mod model_dialog;
pub mod model_menu;
pub mod notice;
mod queued;
pub mod queued_actions;
mod send_button;
pub mod send_modes;

use rune::{
    ClipboardContent, Cx, El, FileDialogOptions, Key, KeyEvent, PhotoPickerOptions, Tx, auto_grow,
    col, el, icon, row, text, text_input,
};
use rune_kit::{Menu, MenuItem, Placement};

use crate::extensions;
use crate::protocol::ClientQueued;
use crate::quote::with_quotes;
use crate::shell::folder_picker::FolderPicker;
use crate::theme::{text as type_, text::medium};
use crate::ui::attachments as chips;
use crate::ui::icon_button;
use crate::ui::icons::{PAPERCLIP, SQUARE};
use crate::ui::quote as quote_card;
use crate::{State, api};
use attachments::Source;
use completion::{KeyStep, Pick};
use history::{Arrow, Step};
use send_button::SQUARE as BUTTON;

pub use drafts::{Drafts, leave, switch};
pub use history::{History, Walk};

/// What a send that went through carried: the draft it was written as, the quotes in front of it, and the
/// files it went with (by their keys in the composer).
pub struct Sent {
    session: u64,
    written: String,
    quotes: Vec<String>,
    files: Vec<u64>,
    /// What an interrupt took back from the queue, to go back in the composer.
    withdrawn: Vec<ClientQueued>,
}

/// The field is two lines tall when empty (web's `rows={2}`) and grows to ten (`max-h-[10lh]`).
const MIN_LINES: usize = 2;
const MAX_LINES: usize = 10;

/// Whether something is open over the conversation that has the keyboard: a sheet, a dialog, a menu, the search.
/// A session that opens meanwhile (a `/new` that was answered, the last one restored) must not take it.
fn overlay_open(s: &State) -> bool {
    s.shell.settings
        || !matches!(s.picker, model_menu::Picker::Closed)
        || !matches!(s.folder_picker, FolderPicker::Closed)
        || s.sessions.search.open
        || s.sessions.menu.is_open()
        || s.sessions.renaming.is_some()
        || s.sessions.deleting.is_some()
        || s.sessions.naming.is_some()
        || s.modes_menu.is_open()
        || s.attach_menu.as_ref().is_some_and(|menu| menu.is_open())
        || s.shell.working.is_open()
        || s.lightbox.is_some()
}

/// The open session's draft: the field's text, or the text a session left behind.
pub fn draft_of(s: &State, session: u64) -> &str {
    if s.current == Some(session) {
        &s.draft.text
    } else {
        s.drafts.of(session)
    }
}

/// Replaces `session`'s draft, the caret at its end.
pub fn set_draft(s: &mut State, session: u64, text: &str) {
    if s.current == Some(session) {
        s.draft.replace_text(text);
        s.draft.set_caret(s.draft.text.len());
    } else {
        s.drafts.set(session, text);
    }
}

pub fn view(s: &State, cx: &mut Cx<State>, session: u64) -> El {
    let t = &s.theme;
    let busy = s.conversation.live.busy;
    let placeholder = if busy {
        format!("{}: {}…", s.mode.label(), s.mode.hint())
    } else {
        "Ask the agent to change something…".to_owned()
    };
    let field = text_input(&s.draft, type_::INTERFACE)
        .key("draft")
        .label("Message")
        .placeholder(&placeholder, t.faint)
        .color(t.ink)
        .w_full()
        // A phone's Return breaks the line, as web's does with a coarse pointer; ⌘Return still sends.
        .return_inserts_newline(cx.touch_controls())
        .on_edit(|s: &mut State| &mut s.draft)
        .on_input_change(|s: &mut State, _: &mut Tx| s.completion.marked = 0)
        .on_submit(|s: &mut State, _| send(s))
        .on_key_preview(keys)
        .on_input_paste(paste);
    let field = auto_grow(field, MIN_LINES, MAX_LINES).w_full();

    let files = s.files.of(session);
    let quotes = s.quotes.of(session);
    let empty = s.draft.text.trim().is_empty() && files.is_empty() && quotes.is_empty();
    let uploading = s.files.uploading(session);

    let mut layer = Vec::new();
    let attach = attach_button(s, &mut layer);
    let stop = busy.then(|| icon_button::danger(t, "stop", "Stop", &SQUARE, BUTTON).on_press(stop));
    let toolbar = row()
        .w_full()
        .gap(6.0)
        .center_y()
        .child(attach)
        .child(model_chip::view(s))
        .child(el().grow(1.0))
        .children(extensions::composer_views(s, &mut layer))
        .children(stop)
        .child(send_button::view(s, busy, empty || uploading, &mut layer));

    // Words quoted from an answer wait above the field, oldest first, each one to take back.
    let quotes = (!quotes.is_empty()).then(|| {
        col().w_full().gap(6.0).children(quotes.iter().map(|words| {
            let taken = words.clone();
            quote_card::view(
                t,
                &format!("quote-{}", quote_card::id_of(words)),
                words,
                Some(Box::new(move |s: &mut State| {
                    if let Some(session) = s.current {
                        s.quotes.remove(session, std::slice::from_ref(&taken));
                    }
                })),
            )
        }))
    });
    // Web's field box: a rule around the field and, under it, the buttons.
    let compose = col()
        .key("compose")
        .w_full()
        .padding(8.0)
        .gap(6.0)
        .fill(t.sunken)
        .border(1.0, t.edge)
        .border_layout()
        .focus_within_ring(1.0, -1.0, t.accent)
        .children(chips::pending(s, session))
        .children(quotes)
        .child(field)
        .child(toolbar);

    // The list floats over the box.
    completion::view(s, cx, &mut layer);

    // Web focuses the field as its composer mounts, which it does for each session. A finger would raise the software
    // keyboard over the transcript each time, which web's mobile browsers do not do; an open overlay keeps what it has.
    // The marker mounts once per session and says, in the build that mounts it, whether to focus: one that stays
    // mounted does not take the keyboard from an overlay that closes later. A session row the keyboard walks keeps it.
    let due = !cx.touch_controls() && !overlay_open(s);
    let focus = el()
        .key(format!("focus-on-open/{session}"))
        .a11y_hidden()
        .on_mount_any(move |tx: &mut Tx| {
            let walking = tx
                .focused()
                .is_some_and(|key| crate::shell::sessions::cursor::row_of(key).is_some());
            if due && !walking {
                tx.focus_when_shown("draft", false);
            }
        });
    let meta = meta::view(s, &mut layer);
    let error = s
        .composer_error
        .as_deref()
        .map(|error| text(error).wrap().font(type_::META).color(t.danger).pb(6.0));
    let queued = queued::view(s, session, cx.window_size().0).map(|queue| queue.pb(8.0));
    col()
        .key("composer")
        .w_full()
        .items_center()
        .child(
            s.width
                .cap(col().w_full())
                .px(16.0)
                .pt(8.0)
                // Web's status line is 24 points under the box; without one the box keeps a margin.
                .pb(if meta.is_some() { 0.0 } else { 8.0 })
                .children(error)
                .children(queued)
                .child(compose)
                .children(meta),
        )
        .child(focus)
        .children(layer)
}

/// The model picker, over the whole window: the shell draws it beside its other layers.
pub fn model_dialog(s: &State, cx: &Cx<State>) -> Option<El> {
    let mut layer = Vec::new();
    model_dialog::view(s, cx, &mut layer);
    // On a phone the layer ends where the keyboard begins, so the full-screen dialog does too.
    let (width, height) = cx.window_size();
    let keyboard = if width < crate::theme::SM {
        cx.keyboard_inset()
    } else {
        0.0
    };
    (!layer.is_empty()).then(|| {
        el().key("model-layer")
            .absolute(0.0, 0.0)
            .w_full()
            .h((height - keyboard).max(0.0))
            .children(layer)
    })
}

/// Sends the draft, the quotes and the files to the open session; the draft clears once the server took
/// them, unless it was edited meanwhile.
pub fn send(s: &mut State) {
    let Some(session) = s.current else { return };
    // The server needs the paths: a send waits for the files still going up.
    if s.files.uploading(session) {
        return;
    }
    let written = s.draft.text.trim().to_owned();
    let quotes = s.quotes.of(session).to_vec();
    let paths = s.files.paths(session);
    if written.is_empty() && paths.is_empty() && quotes.is_empty() {
        return;
    }
    // A command is not a message: it never enters the transcript or the history, and its arguments are not files.
    if let Some(command) = commands::parse(&written, !quotes.is_empty(), !paths.is_empty()) {
        set_draft(s, session, "");
        s.walk = None;
        s.completion.marked = 0;
        commands::run(s, session, command);
        return;
    }
    // One message at a time: a second press while the first is on its way would send it twice.
    if s.sent.is_busy() {
        return;
    }
    let files = s.files.of(session).iter().map(|file| file.key).collect();
    let body = with_quotes(&quotes, &written);
    let mode = send_modes::wire(s.mode, s.conversation.live.busy);
    // Remembered as it is sent, as web does: the one write the composer makes, never one in a frame.
    s.history.remember(session, &body);
    s.walk = None;
    s.composer_error = None;
    s.sent.request(s.servers.clone(), move |servers| {
        api::send(&servers.current(), session, &body, &paths, mode).map(|withdrawn| Sent {
            session,
            written,
            quotes,
            files,
            withdrawn,
        })
    });
}

/// The server took a message: what it carried is no longer waiting in the composer. The draft stays if it
/// was edited meanwhile, and so do quotes and files added. What an interrupt took back from the queue comes
/// back in, as Stop's does.
pub fn sent(s: &mut State, tx: &mut Tx, sent: Sent) {
    let session = sent.session;
    if draft_of(s, session).trim() == sent.written {
        set_draft(s, session, "");
    }
    s.quotes.remove(session, &sent.quotes);
    s.files.remove(session, &sent.files);
    if s.current == Some(session) {
        s.mode = send_modes::after_send(s.mode);
    }
    for item in &sent.withdrawn {
        queued_actions::back(s, tx, session, item);
    }
}

/// Stop has a request of its own: one pressed while a send is on its way must not take that send's answer.
fn stop(s: &mut State) {
    let Some(session) = s.current else { return };
    s.stopped.request(s.servers.clone(), move |servers| {
        api::abort(&servers.current(), session).map(|withdrawn| (session, withdrawn))
    });
}

/// The stop's answer: the messages the person had queued go back in the composer, as ✎ puts one back.
pub fn stopped(
    s: &mut State,
    tx: &mut Tx,
    answer: Result<(u64, Vec<ClientQueued>), String>,
) -> bool {
    match answer {
        Ok((session, withdrawn)) => {
            // Every one goes back, so no short circuit.
            let mut shown = false;
            for item in &withdrawn {
                shown |= queued_actions::back(s, tx, session, item);
            }
            shown
        }
        Err(error) => {
            s.composer_error = Some(error);
            true
        }
    }
}

/// The keys the field does not take: the completion list's, then the history's, as web's `onKeyDown` asks them.
fn keys(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    completion_key(s, event) || arrows(s, event, tx)
}

/// While the list is open: the arrows move its mark, Tab or Enter pick, Escape closes it.
fn completion_key(s: &mut State, event: &KeyEvent) -> bool {
    if s.draft.is_composing() {
        return false;
    }
    let rows = s.completion.rows(&s.draft);
    let marked = s.completion.marked.min(rows.len().saturating_sub(1));
    match completion::key_step(rows.len(), marked, &event.key, event.mods.shift) {
        KeyStep::Mark(at) => s.completion.marked = at,
        KeyStep::Pick => pick_candidate(s, &rows[marked]),
        KeyStep::Dismiss => s.completion.dismissed = Some(s.draft.text.clone()),
        KeyStep::Pass => return false,
    }
    true
}

/// A row picked, by key or by press.
pub fn pick_candidate(s: &mut State, candidate: &completion::Candidate) {
    let Some(session) = s.current else { return };
    // With something attached or quoted a command is words, not a command.
    let instant_ok = s.files.of(session).is_empty() && s.quotes.of(session).is_empty();
    match completion::pick(candidate, &s.draft.text, instant_ok) {
        Pick::Text { text, caret, close } => {
            s.completion.dismissed = close.then(|| text.clone());
            // Recorded, so undo takes the pick back.
            s.draft.replace_text_recorded(text);
            s.draft.set_caret(caret);
        }
        Pick::Run(instant) => {
            set_draft(s, session, "");
            match instant {
                completion::Instant::New => commands::run(s, session, commands::Command::New),
                completion::Instant::Model => model_menu::toggle(s),
            }
        }
    }
    s.completion.marked = 0;
}

/// ArrowUp and ArrowDown at the edges of the field walk through what was sent, as web's `use-history.ts`.
fn arrows(s: &mut State, event: &KeyEvent, _tx: &mut Tx) -> bool {
    let arrow = match &event.key {
        Key::Up => Arrow::Up,
        Key::Down => Arrow::Down,
        _ => return false,
    };
    let mods = event.mods;
    let Some(session) = s.current else {
        return false;
    };
    if mods.shift || mods.alt || mods.ctrl || mods.cmd || mods.logo || s.draft.is_composing() {
        return false;
    }
    let caret = s.draft.range();
    match history::step(
        s.history.of(session),
        &mut s.walk,
        arrow,
        &s.draft.text,
        caret,
    ) {
        Step::Show(text) => {
            set_draft(s, session, &text);
            true
        }
        Step::Swallow => true,
        Step::Pass => false,
    }
}

/// Files and pictures on the clipboard attach instead of pasting; text pastes as it does.
fn paste(s: &mut State, content: &ClipboardContent, _tx: &mut Tx) -> bool {
    let Some(session) = s.current else {
        return false;
    };
    let sources: Vec<Source> = if !content.files().is_empty() {
        content.files().iter().cloned().map(Source::Path).collect()
    } else if let Some(image) = content.image() {
        vec![Source::Bytes {
            name: "image.png".to_owned(),
            data: image.png().to_vec(),
        }]
    } else {
        return false;
    };
    attachments::attach(s, session, sources);
    true
}

/// The attach button: the platform's file picker, or where there is a photo library a menu of the two. The
/// menu's layer goes to `layer`.
fn attach_button(s: &State, layer: &mut Vec<El>) -> El {
    let t = &s.theme;
    let button = icon_button::view(t, "attach", "Attach a file", &PAPERCLIP, BUTTON, None);
    let Some(menu) = &s.attach_menu else {
        return button.on_press(pick_files);
    };
    Menu::new("attach-menu")
        .label("Attach")
        .trigger(button)
        .open_state(menu, |s: &mut State| s.attach_menu.get_or_insert_default())
        .placement(Placement::TopStart)
        .focus_return("draft")
        // A line under each name, as the send modes have: rows a finger can hit.
        .item(
            MenuItem::new("Photo Library")
                .key("attach-photos")
                .description("pictures from Photos")
                .on_select_tx(pick_photos),
        )
        .item(
            MenuItem::new("Files")
                .key("attach-files")
                .description("anything in the Files app")
                .on_select_tx(pick_files),
        )
        .build(t.kit(), layer)
}

/// The system photo picker; HEIC comes as JPEG (`PhotoRepresentation::Compatible`), which the server knows.
fn pick_photos(_: &mut State, tx: &mut Tx) {
    let options = PhotoPickerOptions::new().selection_limit(None);
    tx.pick_photos(options, |s: &mut State, picked, _| match picked {
        Ok(Some(photos)) => {
            if let Some(session) = s.current {
                attachments::attach(s, session, photos.into_iter().map(Source::Handle).collect());
            }
        }
        Ok(None) => {}
        Err(error) => s.composer_error = Some(format!("Could not open the photo library: {error}")),
    });
}

/// The platform's own file picker.
fn pick_files(_: &mut State, tx: &mut Tx) {
    let options = FileDialogOptions {
        title: "Attach files".into(),
        ..FileDialogOptions::default()
    };
    tx.open_files(options, |s: &mut State, picked, _| match picked {
        Ok(Some(paths)) => dropped(s, paths),
        Ok(None) => {}
        Err(error) => s.composer_error = Some(format!("Could not open the file picker: {error}")),
    });
}

/// Files picked or dropped: they join the open conversation. A folder cannot be uploaded, so its path goes
/// into the draft at the caret instead.
pub fn dropped(s: &mut State, paths: Vec<std::path::PathBuf>) {
    let Some(session) = s.current else {
        return;
    };
    let (folders, files): (Vec<_>, Vec<_>) = paths.into_iter().partition(|path| path.is_dir());
    for folder in folders {
        let before = &s.draft.text[..s.draft.range().0];
        let gap = if before.is_empty() || before.ends_with(char::is_whitespace) {
            ""
        } else {
            " "
        };
        s.draft.insert(&format!("{gap}{} ", folder.display()));
    }
    attachments::attach(s, session, files.into_iter().map(Source::Path).collect());
}

/// Full-window cue while files are dragged over the window (web's `drop-overlay.tsx`).
pub fn drop_overlay(s: &State) -> Option<El> {
    let t = &s.theme;
    s.dropping.then(|| {
        el().key("drop-overlay")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .fill(t.canvas.alpha(0.7))
            .padding(24.0)
            .center()
            .child(
                col()
                    .w_full()
                    .max_w(384.0)
                    .items_center()
                    .gap(12.0)
                    .padding(32.0)
                    .fill(t.panel)
                    .border(2.0, t.accent)
                    .child(
                        el().w(48.0)
                            .h(48.0)
                            .center()
                            .fill(t.raised)
                            .child(icon(&PAPERCLIP, 20.0).color(t.accent)),
                    )
                    .child(
                        text("Drop to attach")
                            .font(medium(type_::INTERFACE))
                            .color(t.ink),
                    )
                    .child(
                        text("The files join this conversation")
                            .font(type_::META)
                            .color(t.faint),
                    ),
            )
    })
}

#[cfg(test)]
mod tests;
