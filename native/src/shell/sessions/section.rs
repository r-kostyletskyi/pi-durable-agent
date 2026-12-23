//! A section's heading (web's `section-header.tsx`): pressing it folds every folder under it, its menu renames it,
//! moves it with its folders and removes the heading. Its folders follow it in the list.
// shortcut: web drags a folder onto a section's heading; here a folder's menu moves it, as web's does too.

use rune::{El, col, icon, row, text};

use super::listing::Section;
use super::{Target, layout, menus};
use crate::State;
use crate::theme::{text as type_, text::medium};
use crate::ui::icon_button::ICON_SM;
use crate::ui::icons::{CHEVRON_DOWN, CHEVRON_RIGHT};
use crate::ui::state_mark;

const CHEVRON: f32 = 12.0;

/// What a section's heading draws, owned, so a row of the virtual list can build it after the listing is gone.
pub struct Head {
    pub id: String,
    name: String,
    folders: usize,
    folded: bool,
    /// The session whose mark a folded section shows.
    marked: Option<u64>,
}

impl Head {
    pub fn of(section: &Section<'_>) -> Self {
        Self {
            id: section.id.clone(),
            name: section.name.clone(),
            folders: section.folders,
            folded: section.folded,
            marked: section.marked.map(|session| session.id),
        }
    }
}

pub fn view(s: &State, section: &Head, touch: bool) -> El {
    let t = &s.theme;
    let id = section.id.clone();
    let naming = s.sessions.naming == Some(Target::Section(id.clone()));
    let header = row()
        .key(format!("section/{id}"))
        .w_full()
        .center_y()
        .gap(4.0)
        .pl(6.0)
        .pr(4.0)
        .hover_group()
        .hover_fill(t.raised.alpha(0.5));
    let button = menus::button(
        t,
        format!("section/{id}/menu"),
        &format!("Actions for section {}", section.name),
        ICON_SM,
    )
    .group_opacity(
        if touch || menus::is_open_on(s, &Target::Section(id.clone())) {
            1.0
        } else {
            0.0
        },
        1.0,
    );
    let menu = menus::trigger(s, Target::Section(id.clone()), button);
    let header = if naming {
        // Unseen while the name is typed, but still there: it is where the menu that asked for the field returned
        // the keyboard, and taking it out from under that moves the keyboard off the field.
        header
            .child(menus::name_field(t, s, "Section name", "", false))
            .child(menu.opacity(0.0).a11y_hidden())
    } else {
        let toggled = id.clone();
        let mut line = row()
            .key(format!("section/{id}/fold"))
            .role("button")
            .label(format!("{} {}", section.name, section.folders))
            .expanded(!section.folded)
            .grow(1.0)
            .min_w(0.0)
            .py(6.0)
            .gap(6.0)
            .center_y()
            .focusable(true)
            .keyboard_focus_only()
            .press_on_return()
            .on_press(move |s: &mut State| layout::toggle_fold(s, &toggled))
            .child(
                icon(
                    if section.folded {
                        &CHEVRON_RIGHT
                    } else {
                        &CHEVRON_DOWN
                    },
                    CHEVRON,
                )
                .color(t.faint),
            )
            .child(
                text(section.name.to_uppercase())
                    .font(medium(type_::META))
                    .color(t.muted)
                    .max_lines(1)
                    .shrink()
                    .min_w(0.0),
            )
            .child(
                text(section.folders.to_string())
                    .font(type_::META)
                    .color(t.faint),
            );
        if section.folded
            && let Some(marked) = section
                .marked
                .and_then(|id| s.rows.iter().find(|row| row.id == id))
        {
            line = line.child(state_mark::view(t, marked));
        }
        header.child(line).child(menu)
    };
    // A rule over the heading, between it and the folders before.
    let empty = (section.folders == 0 && !section.folded).then(|| {
        text("Move a folder here from its menu")
            .font(type_::META)
            .color(t.faint)
            .px(8.0)
            .py(6.0)
    });
    col()
        .key(format!("section-block/{id}"))
        .w_full()
        .mt(8.0)
        .pt(4.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.edge_soft)
        .child(header)
        .children(empty)
}
