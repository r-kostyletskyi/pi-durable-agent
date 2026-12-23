//! The rename form (web's `rename-form.tsx`, a `Popover` under the row's `⋯`) and the question before a delete (its
//! `AlertDialog`, a `Dialog`). Neither closes while its request is on its way: Escape and Cancel answer nothing then.

use rune::{El, Tx, col, row, text};
use rune_kit::{ButtonVariant, Dialog, Placement, Popover, TextInput};

use super::actions::{self, MAX_NAME};
use crate::State;
use crate::theme::{text as type_, text::medium};
use crate::ui::text_button::{answer, destructive, plain, primary};

/// Web's `max-w-md`.
const WIDTH: f32 = 448.0;

pub fn view(s: &State, layer: &mut Vec<El>) {
    rename(s, layer);
    delete(s, layer);
}

/// Web's `w-64`: the rename form is a popover under the row's `⋯`, which the keyboard returns to.
const POPOVER: f32 = 256.0;

fn rename(s: &State, layer: &mut Vec<El>) {
    let Some(form) = &s.sessions.renaming else {
        return;
    };
    let t = &s.theme;
    let id = form.id;
    let pending = s.sessions.pending;
    let field = TextInput::new(&form.draft)
        .label("Session name")
        .placeholder("Leave empty for automatic name")
        .width(None)
        .autofocus()
        .on_edit_opt(|s: &mut State| s.sessions.renaming.as_mut().map(|form| &mut form.draft))
        .on_submit(|s: &mut State, _: &mut Tx| actions::save_name(s))
        // Web's `maxLength`: the field keeps nothing past it, typed or pasted.
        .max_len(MAX_NAME)
        .build(t.kit())
        .key("rename-name");
    let save = primary(t, "Save")
        .disabled(pending)
        .on_press(|s: &mut State| actions::save_name(s))
        .build(t.kit())
        .key("rename-save");
    let body = col()
        .w_full()
        .gap(8.0)
        .child(text("Session name").font(type_::META).color(t.muted))
        .child(field)
        .child(
            row()
                .w_full()
                .justify_end()
                .gap(4.0)
                .child(
                    plain("Cancel", ButtonVariant::GhostMuted)
                        .on_press(|s: &mut State, tx: &mut Tx| cancel_rename(s, tx))
                        .build(t.kit())
                        .key("rename-cancel"),
                )
                .child(save),
        );
    // The row the form belongs to: its menu's anchor, and its `⋯` takes the keyboard back.
    let (menu, _) = super::menus::names(&super::Target::Session(id));
    Popover::new("rename-popover")
        .label("Rename session")
        .open(true)
        .anchor_key(format!("{menu}-trigger"))
        .placement(Placement::BottomStart)
        .min_width(POPOVER)
        .max_width(POPOVER)
        .close_on_escape(true)
        .focus_return(true)
        .focus_return_key(format!("row/{id}/menu"))
        .on_close(|s: &mut State| close_rename(s))
        .child(body)
        .build_overlay(t.kit(), layer);
}

/// Cancel: the keyboard goes back to the row's `⋯`, as it does when the popover is closed by its own keys.
fn cancel_rename(s: &mut State, tx: &mut Tx) {
    let id = s.sessions.renaming.as_ref().map(|form| form.id);
    close_rename(s);
    if let (Some(id), None) = (id, &s.sessions.renaming) {
        tx.focus(format!("row/{id}/menu"), true);
    }
}

fn close_rename(s: &mut State) {
    if !s.sessions.pending {
        s.sessions.renaming = None;
    }
}

fn delete(s: &State, layer: &mut Vec<El>) {
    let Some(asked) = &s.sessions.deleting else {
        return;
    };
    let t = &s.theme;
    let pending = s.sessions.pending;
    let sure = if pending {
        "Deleting…"
    } else {
        "Yes, delete"
    };
    let yes = answer(destructive(t, sure), sure, true)
        .disabled(pending)
        .on_press(|s: &mut State| actions::confirm_delete(s))
        .build(t.kit())
        .key("delete-yes");
    let no = answer(plain("No", ButtonVariant::GhostMuted), "No", false)
        .disabled(pending)
        .on_press(|s: &mut State| close_delete(s))
        .build(t.kit())
        .key("delete-no");
    // Web's `AlertDialogHeader`: the title in `text-interface` medium over a `text-meta` description, no close button.
    let header = col()
        .w_full()
        .gap(2.0)
        .px(12.0)
        .py(10.0)
        .child(
            text(format!("Delete “{}”?", asked.title))
                .font(medium(type_::INTERFACE))
                .color(t.ink)
                .wrap(),
        )
        .child(
            text("It disappears for good.")
                .font(type_::META)
                .color(t.muted),
        );
    Dialog::alert("delete-dialog", format!("Delete “{}”?", asked.title))
        .open(true)
        .header(false)
        // The header is drawn below, so the kit's own would say it twice; the dialog still carries it for assistive technology.
        .description("It disappears for good.")
        .width(WIDTH)
        .fit()
        .child(header)
        .footer(row().gap(8.0).child(no).child(yes))
        .on_close(|s: &mut State| close_delete(s))
        .build(t.kit(), layer);
}

fn close_delete(s: &mut State) {
    if !s.sessions.pending {
        s.sessions.deleting = None;
    }
}
