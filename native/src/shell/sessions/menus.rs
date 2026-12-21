//! The `⋯` menus of a row, a folder and a section (web's `DropdownMenu`s), as `rune-kit`'s `Menu`. One `MenuState`
//! serves them all: only one is ever open, and `menu_for` says whose it is, so the others are built without it.

use rune::{El, Tx, el, icon, row};
use rune_kit::{Menu, MenuEntry, MenuItem, Placement};

use super::layout::FolderLookPatch;
use super::{Target, actions, layout};
use crate::State;
use crate::folders::{
    FOLDER_COLORS, FolderColor, SECTION, is_section, move_section, move_to_section,
};
use crate::protocol::SessionSummary;
use crate::theme::{Theme, text as type_};
use crate::ui::icon_button;
use crate::ui::icons::{
    ARCHIVE, ARCHIVE_RESTORE, ARROW_DOWN, ARROW_UP, ELLIPSIS, PENCIL, PLUS, TRASH,
};

/// How long a menu takes to close and hand the keyboard back: the name field opens after it.
const CLOSING: f64 = 0.35;
/// The icons beside an item, web's `size-4`.
const MARK: f32 = 16.0;

/// Opens the menu of `target`: it is the one `MenuState` now answers for.
pub fn open(s: &mut State, target: Target) {
    s.sessions.menu_for = Some(target);
    s.sessions.menu.open();
}

/// Whether the open menu is on `target`.
pub fn is_open_on(s: &State, target: &Target) -> bool {
    s.sessions.menu.is_open() && s.sessions.menu_for.as_ref() == Some(target)
}

/// The `⋯` button of a row of a list. A mouse shows it on hover (the caller dims it), a finger always has it.
/// `side` is web's `size-6`. A session row has its own, `icon_button::on_raised`.
pub fn button(t: &Theme, key: String, label: &str, side: f32) -> El {
    icon_button::view(t, &key, label, &ELLIPSIS, side, None)
}

/// The key a target's menu is mounted under, and what it is called.
pub fn names(target: &Target) -> (String, &'static str) {
    match target {
        Target::Session(id) => (format!("row/{id}/menu-popup"), "Session actions"),
        Target::Folder(cwd) => (format!("folder/{cwd}/menu-popup"), "Folder actions"),
        Target::Section(id) => (format!("section/{id}/menu-popup"), "Section actions"),
    }
}

/// A menu for `target`, in the kit's own look.
fn styled(target: &Target) -> Menu {
    let (key, label) = names(target);
    Menu::new(key).label(label).placement(Placement::BottomEnd)
}

/// The anchor of `target`'s menu around its `⋯` button. The list is clipped and kept between frames, so only this
/// sits in it: the open menu itself is `overlay`, mounted at the window's root, anchored to this by key.
pub fn trigger(s: &State, target: Target, button: El) -> El {
    let own = target.clone();
    styled(&target)
        .trigger(button)
        .on_toggle(move |s: &mut State| open(s, own.clone()))
        .build_trigger(s.theme.kit())
}

/// The open menu, with `items` in it; nothing while it is shut.
pub fn overlay(s: &State, target: &Target, layer: &mut Vec<El>, items: impl FnOnce(Menu) -> Menu) {
    if !s.sessions.menu.is_open() {
        return;
    }
    items(styled(target).open_state(&s.sessions.menu, |s: &mut State| &mut s.sessions.menu))
        .build_overlay(s.theme.kit(), layer);
}

fn lead(t: &Theme, mark: &'static rune::Icon) -> El {
    icon(mark, MARK).color(t.muted)
}

/// The extensions' items of a session's menu, above the app's and apart from them, as web's.
pub fn extensions(s: &State, row: &SessionSummary, mut menu: Menu) -> Menu {
    let session = crate::extensions::row_of(row);
    let mut any = false;
    for (folder, item) in crate::extensions::session_menu(s) {
        let (id, run) = (row.id, item.run);
        let entry = MenuItem::new((item.label)(&session))
            .key(format!("session-menu/{id}/{folder}:{}", item.id))
            .lead(lead(&s.theme, (item.icon)(&session)));
        menu = menu.item(match item.submenu {
            Some(rows) => entry.submenu_entries(rows(s, id)),
            None => entry.on_select_tx(move |s: &mut State, tx: &mut Tx| run(s, tx, id)),
        });
        any = true;
    }
    if any { menu.separator() } else { menu }
}

/// The extensions' items of a folder's menu, under its New session as web's `folder-actions.tsx` has them.
fn folder_extensions(s: &State, cwd: &str, mut menu: Menu) -> Menu {
    for (folder, item) in crate::extensions::folder_menu(s) {
        let (path, run) = (cwd.to_owned(), item.run);
        menu = menu.item(
            MenuItem::new(item.label)
                .key(format!("folder-menu/{folder}:{}", item.id))
                .lead(lead(&s.theme, item.icon))
                .on_select_tx(move |s: &mut State, tx: &mut Tx| run(s, tx, &path)),
        );
    }
    menu
}

/// A session's: Rename, Archive or Restore, Delete.
pub fn session(t: &Theme, id: u64, archived: bool, pending: bool, menu: Menu) -> Menu {
    menu.item(
        MenuItem::new("Rename")
            .key(format!("session-menu/{id}/rename"))
            .lead(lead(t, &PENCIL))
            .on_select_tx(move |s: &mut State, tx: &mut Tx| {
                actions::start_rename(s, id);
                tx.focus("rename-name", true);
            }),
    )
    .item(
        MenuItem::new(if archived { "Restore" } else { "Archive" })
            .key(format!("session-menu/{id}/archive"))
            .lead(lead(t, if archived { &ARCHIVE_RESTORE } else { &ARCHIVE }))
            .aria_disabled(pending)
            .on_select(move |s: &mut State| actions::set_archived(s, id, !archived)),
    )
    .item(
        MenuItem::new("Delete")
            .key(format!("session-menu/{id}/delete"))
            .lead(lead(t, &TRASH))
            .on_select(move |s: &mut State| actions::ask_delete(s, id)),
    )
}

fn swatch(t: &Theme, color: FolderColor) -> El {
    // A small square of the folder hue, web's `size-2`.
    el().w(8.0).h(8.0).fill(color.role(t))
}

/// The colours, then Default.
fn colours(t: &Theme, cwd: &str, current: Option<FolderColor>) -> Vec<MenuEntry> {
    let mut entries: Vec<MenuEntry> = FOLDER_COLORS
        .iter()
        .map(|&color| {
            let to = cwd.to_owned();
            MenuEntry::item(
                MenuItem::new(capitalised(color.name()))
                    .key(format!("folder-menu/colour/{}", color.name()))
                    .lead(swatch(t, color))
                    .checked(current == Some(color))
                    .on_select(move |s: &mut State| {
                        layout::set_look(
                            s,
                            &to,
                            FolderLookPatch {
                                color: Some(Some(color)),
                                ..Default::default()
                            },
                        );
                    }),
            )
        })
        .collect();
    let to = cwd.to_owned();
    entries.push(MenuEntry::Separator);
    entries.push(MenuEntry::item(
        MenuItem::new("Default")
            .key("folder-menu/colour/default")
            .on_select(move |s: &mut State| {
                layout::set_look(
                    s,
                    &to,
                    FolderLookPatch {
                        color: Some(None),
                        ..Default::default()
                    },
                );
            }),
    ));
    entries
}

fn capitalised(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// What a folder's menu knows about its place.
pub struct FolderMenu<'a> {
    pub cwd: &'a str,
    pub color: Option<FolderColor>,
    pub can_move_up: bool,
    pub can_move_down: bool,
    pub sections: &'a [(String, String)],
    pub section: Option<&'a str>,
    pub full_order: &'a [String],
    /// The folder just above and just below it among those drawn, which a move swaps with.
    pub up: Option<&'a str>,
    pub down: Option<&'a str>,
}

/// A folder's: New session here and the extensions' items, Rename, Colour, Section, Move up and down.
pub fn folder(s: &State, info: &FolderMenu<'_>, menu: Menu) -> Menu {
    let t = &s.theme;
    let cwd = info.cwd.to_owned();
    let new_here = cwd.clone();
    let renamed = cwd.clone();
    let mut sections: Vec<MenuEntry> = vec![MenuEntry::item(
        MenuItem::new("None")
            .key("folder-menu/section/none")
            .checked(info.section.is_none())
            .on_select({
                let (cwd, order) = (cwd.clone(), info.full_order.to_vec());
                move |s: &mut State| layout::set_order(s, move_to_section(&order, &cwd, None))
            }),
    )];
    for (id, name) in info.sections {
        let (cwd, order, target) = (cwd.clone(), info.full_order.to_vec(), id.clone());
        sections.push(MenuEntry::item(
            MenuItem::new(name.clone())
                .key(format!("folder-menu/section/{id}"))
                .checked(info.section == Some(id.as_str()))
                .on_select(move |s: &mut State| {
                    layout::set_order(s, move_to_section(&order, &cwd, Some(&target)));
                }),
        ));
    }
    sections.push(MenuEntry::Separator);
    let (new_cwd, order) = (cwd.clone(), info.full_order.to_vec());
    sections.push(MenuEntry::item(
        MenuItem::new("New section")
            .key("folder-menu/section/new")
            .lead(lead(t, &PLUS))
            .on_select_tx(move |s: &mut State, tx: &mut Tx| new_section(s, tx, &new_cwd, &order)),
    ));
    let swap = |other: Option<&str>| {
        let (cwd, order, other) = (
            cwd.clone(),
            info.full_order.to_vec(),
            other.map(str::to_owned),
        );
        move |s: &mut State| {
            if let Some(other) = &other
                && let (Some(from), Some(to)) = (
                    order.iter().position(|id| *id == cwd),
                    order.iter().position(|id| id == other),
                )
            {
                let mut next = order.clone();
                let moved = next.remove(from);
                next.insert(to, moved);
                layout::set_order(s, next);
            }
        }
    };
    let menu = menu.item(
        MenuItem::new("New session")
            .key("folder-menu/new")
            .lead(lead(t, &PLUS))
            .on_select(move |s: &mut State| {
                crate::composer::commands::new_session(s, Some(new_here.clone()))
            }),
    );
    folder_extensions(s, &cwd, menu)
        .separator()
        .item(
            MenuItem::new("Rename")
                .key("folder-menu/rename")
                .lead(lead(t, &PENCIL))
                .on_select_tx(move |s: &mut State, tx: &mut Tx| {
                    start_naming_soon(s, tx, Target::Folder(renamed.clone()));
                }),
        )
        .item(
            MenuItem::new("Colour")
                .key("folder-menu/colour")
                .submenu_entries(colours(t, &cwd, info.color)),
        )
        .item(
            MenuItem::new("Section")
                .key("folder-menu/section")
                .submenu_entries(sections),
        )
        .separator()
        .item(
            MenuItem::new("Move up")
                .key("folder-menu/up")
                .lead(lead(t, &ARROW_UP))
                .aria_disabled(!info.can_move_up)
                .on_select(swap(info.up)),
        )
        .item(
            MenuItem::new("Move down")
                .key("folder-menu/down")
                .lead(lead(t, &ARROW_DOWN))
                .aria_disabled(!info.can_move_down)
                .on_select(swap(info.down)),
        )
}

/// A section's: Rename, Move up and down, Remove section.
pub fn section(
    t: &Theme,
    id: &str,
    can_up: bool,
    can_down: bool,
    full_order: &[String],
    menu: Menu,
) -> Menu {
    let renamed = id.to_owned();
    let (up_id, up_order) = (id.to_owned(), full_order.to_vec());
    let (down_id, down_order) = (id.to_owned(), full_order.to_vec());
    let removed = id.to_owned();
    menu.item(
        MenuItem::new("Rename")
            .key("section-menu/rename")
            .lead(lead(t, &PENCIL))
            .on_select_tx(move |s: &mut State, tx: &mut Tx| {
                start_naming_soon(s, tx, Target::Section(renamed.clone()));
            }),
    )
    .separator()
    .item(
        MenuItem::new("Move up")
            .key("section-menu/up")
            .lead(lead(t, &ARROW_UP))
            .aria_disabled(!can_up)
            .on_select(move |s: &mut State| {
                layout::set_order(s, move_section(&up_order, &up_id, -1))
            }),
    )
    .item(
        MenuItem::new("Move down")
            .key("section-menu/down")
            .lead(lead(t, &ARROW_DOWN))
            .aria_disabled(!can_down)
            .on_select(move |s: &mut State| {
                layout::set_order(s, move_section(&down_order, &down_id, 1))
            }),
    )
    .separator()
    .item(
        MenuItem::new("Remove section")
            .key("section-menu/remove")
            .lead(lead(t, &TRASH))
            .on_select(move |s: &mut State| layout::remove_section(s, &removed)),
    )
}

/// Asks for the name field of `target` once its menu is gone (`sessions::poll` opens it).
pub fn start_naming_soon(s: &mut State, tx: &mut Tx, target: Target) {
    let at = tx.clock() + CLOSING;
    s.sessions.naming_next = Some((target, at));
    tx.wake_at_key(super::NAMING, at);
}

/// Puts the heading's name in a field: the keyboard goes there once the menu is gone. `current` is what the field
/// starts with when the target is not in the list (it never is, but the caller names it).
pub fn start_naming(s: &mut State, tx: &mut Tx, target: Target, current: &str) {
    let name = match &target {
        Target::Folder(cwd) => s
            .sessions
            .layout
            .shown()
            .folders
            .get(cwd)
            .and_then(|look| look.name.clone())
            .unwrap_or_else(|| crate::format::folder_name(Some(cwd)).to_owned()),
        Target::Section(id) => s
            .sessions
            .layout
            .shown()
            .sections
            .get(id)
            .map_or_else(|| current.to_owned(), |section| section.name.clone()),
        Target::Session(_) => return,
    };
    let mut draft = rune::TextEdit::new(&name);
    draft.set_selection(0, name.len());
    s.sessions.name_draft = draft;
    s.sessions.naming = Some(target);
    tx.focus("heading-name", true);
}

/// A new section, in the order with the folder first in it, its name already in a field.
fn new_section(s: &mut State, tx: &mut Tx, cwd: &str, order: &[String]) {
    let id = format!("{SECTION}{}", base36(crate::state::unix_ms() as u64));
    let mut next: Vec<String> = order.to_vec();
    next.push(id.clone());
    layout::set_section(
        s,
        &id,
        "New section",
        Some(move_to_section(&next, cwd, Some(&id))),
    );
    // The section exists at once; its name field opens when the menu is gone.
    start_naming_soon(s, tx, Target::Section(id));
}

/// `Date.now().toString(36)`.
fn base36(mut n: u64) -> String {
    if n == 0 {
        return "0".to_owned();
    }
    let mut digits = Vec::new();
    while n > 0 {
        digits.push(char::from_digit((n % 36) as u32, 36).unwrap_or('0'));
        n /= 36;
    }
    digits.iter().rev().collect()
}

/// A heading's field is done: Enter keeps the name typed, Escape leaves it as it was. Only the first of the two
/// decides, as `naming` goes at once.
pub fn finish_naming(s: &mut State, keep: bool) {
    let Some(target) = s.sessions.naming.take() else {
        return;
    };
    if !keep {
        return;
    }
    let typed = s.sessions.name_draft.text.trim().to_owned();
    let typed: String = typed
        .chars()
        .take(crate::folders::MAX_FOLDER_NAME)
        .collect();
    match target {
        Target::Folder(cwd) => {
            let own = crate::format::folder_name(Some(&cwd)).to_owned();
            // Empty, or the folder's own name, is no name.
            let name = if typed.is_empty() || typed == own {
                None
            } else {
                Some(typed)
            };
            layout::set_look(
                s,
                &cwd,
                FolderLookPatch {
                    name: Some(name),
                    ..Default::default()
                },
            );
        }
        Target::Section(id) if !typed.is_empty() && is_section(&id) => {
            layout::set_section(s, &id, &typed, None);
        }
        _ => {}
    }
}

/// The row of a heading with a field in place of its name: web's inline input, Enter and Escape.
pub fn name_field(t: &Theme, s: &State, label: &str, placeholder: &str, mono: bool) -> El {
    use rune::text_input;
    let style = if mono { type_::CODE } else { type_::META };
    row().w_full().grow(1.0).min_w(0.0).py(2.0).child(
        el().w_full()
            .px(8.0)
            .py(4.0)
            .fill(t.canvas)
            .border(1.0, t.edge_soft)
            .focus_within_ring(1.0, -1.0, t.accent)
            .child(
                text_input(&s.sessions.name_draft, style)
                    .key("heading-name")
                    .label(label)
                    .placeholder(placeholder, t.faint)
                    .color(t.ink)
                    .single_line()
                    .max_len(crate::folders::MAX_FOLDER_NAME)
                    .w_full()
                    .on_edit(|s: &mut State| &mut s.sessions.name_draft)
                    .on_submit(|s: &mut State, _| finish_naming(s, true))
                    .on_key_preview(|s: &mut State, event: &rune::KeyEvent, _: &mut Tx| {
                        if event.key == rune::Key::Escape {
                            finish_naming(s, false);
                            return true;
                        }
                        false
                    })
                    .on_focus_change(|s: &mut State, focused: bool, _: &mut Tx| {
                        // Leaving the field by any other way keeps what was typed, as web's blur does.
                        if !focused && s.sessions.naming.is_some() {
                            finish_naming(s, true);
                        }
                    }),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_section_id_is_the_time_in_base_36_as_javascript_writes_it() {
        assert_eq!(base36(0), "0");
        assert_eq!(base36(35), "z");
        assert_eq!(base36(36), "10");
        assert_eq!(base36(1_750_000_800_000), "mbxtaj9c");
    }
}
