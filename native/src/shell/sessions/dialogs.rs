//! The rename form (web's `rename-form.tsx`, a `Popover` under the row's `⋯`) and the question before a delete (its
//! `AlertDialog`, a `Dialog`). Neither closes while its request is on its way: Escape and Cancel answer nothing then.

use rune::{El, Tx, col, row, text, text_input};
use rune_kit::{Dialog, Placement, Popover};

use super::actions::{self, MAX_NAME};
use crate::State;
use crate::theme::text as type_;
use crate::ui::text_button::view as text_button;

/// Web's `sm:max-w-sm`.
const WIDTH: f32 = 384.0;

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
    let field = text_input(&form.draft, type_::UI)
        .key("rename-name")
        .label("Session name")
        .placeholder("Leave empty for automatic name", t.faint)
        .color(t.ink)
        .single_line()
        .w_full()
        .autofocus()
        .on_edit_opt(|s: &mut State| s.sessions.renaming.as_mut().map(|form| &mut form.draft))
        .on_submit(|s: &mut State, _: &mut Tx| actions::save_name(s))
        // Web's `maxLength`: the field keeps nothing past it, typed or pasted.
        .max_len(MAX_NAME);
    let save = text_button(t, "rename-save", "Save", t.on_accent).fill(t.accent);
    let save = if pending {
        save.disabled(true).opacity(0.5)
    } else {
        save.hover_fill(t.accent.alpha(0.9))
            .on_press(|s: &mut State| actions::save_name(s))
    };
    let body = col()
        .w_full()
        .gap(8.0)
        .child(text("Session name").font(type_::META).color(t.muted))
        .child(
            row()
                .w_full()
                .px(10.0)
                .py(6.0)
                .fill(t.canvas)
                .border(1.0, t.edge_soft)
                .focus_within_ring(1.0, -1.0, t.accent)
                .child(field),
        )
        .child(
            row()
                .w_full()
                .justify_end()
                .gap(4.0)
                .child(
                    text_button(t, "rename-cancel", "Cancel", t.muted)
                        .on_press(|s: &mut State, tx: &mut Tx| cancel_rename(s, tx)),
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
        .gutter(4.0)
        .min_width(POPOVER)
        .max_width(POPOVER)
        .padding(8.0)
        .surface_fill(t.panel)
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
    let yes = text_button(
        t,
        "delete-yes",
        if pending {
            "Deleting…"
        } else {
            "Yes, delete"
        },
        t.on_accent,
    )
    .fill(t.danger);
    let yes = if pending {
        yes.disabled(true).opacity(0.5)
    } else {
        yes.hover_fill(t.danger.alpha(0.9))
            .on_press(|s: &mut State| actions::confirm_delete(s))
    };
    let no = text_button(t, "delete-no", "No", t.muted);
    let no = if pending {
        no.disabled(true).opacity(0.5)
    } else {
        no.on_press(|s: &mut State| close_delete(s))
    };
    Dialog::alert("delete-dialog", format!("Delete “{}”?", asked.title))
        .open(true)
        .width(WIDTH)
        .fit()
        .description("It disappears for good.")
        .footer(row().gap(8.0).child(no).child(yes))
        .on_close(|s: &mut State| close_delete(s))
        .build(t.kit(), layer);
}

fn close_delete(s: &mut State) {
    if !s.sessions.pending {
        s.sessions.deleting = None;
    }
}
