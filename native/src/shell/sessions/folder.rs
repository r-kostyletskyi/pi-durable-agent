//! One folder of the list (web's `folder-group.tsx`): a header that folds it, then its sessions five at a time with
//! "more" and "Less" under them. A folded folder shows the mark of what works or waits in it.
// shortcut: web animates a fold and a page opening, and drags a folder to reorder: here both are instant, and the
// folder's menu moves it, up and down and into a section.

use rune::{El, icon, row, text};

use super::listing::Group;
use super::{Target, layout, menus};
use crate::State;
use crate::folders::{FOLDER_PAGE, FolderColor, LOOSE};
use crate::theme::{Theme, text as type_};
use crate::ui::icon_button::ICON_SM;
use crate::ui::icons::{CHEVRON_DOWN, CHEVRON_RIGHT, CHEVRON_UP, FOLDER};
use crate::ui::{match_text, state_mark};

/// The chevron before the name, web's `size-3`, and the folder icon, `size-4`.
const CHEVRON: f32 = 12.0;
const FOLDER_ICON: f32 = 16.0;

/// What a folder's header draws, owned, so a row of the virtual list can build it after the listing is gone.
pub struct Head {
    pub cwd: String,
    name: String,
    ranges: Vec<(usize, usize)>,
    color: Option<FolderColor>,
    count: usize,
    folded: bool,
    /// The session whose mark a folded folder shows.
    marked: Option<u64>,
}

impl Head {
    pub fn of(group: &Group<'_>) -> Self {
        Self {
            cwd: group.cwd.clone(),
            name: group.name.clone(),
            ranges: group.ranges.clone(),
            color: group.color,
            count: group.rows.len(),
            folded: group.folded,
            marked: group.marked().map(|session| session.id),
        }
    }
}

/// The folder's header: its fold, its extensions' items and its menu. Its sessions are rows of their own.
pub fn header(s: &State, group: &Head, touch: bool) -> El {
    let t = &s.theme;
    let cwd = group.cwd.clone();
    let naming = s.sessions.naming == Some(Target::Folder(cwd.clone()));
    let header = row()
        .key(format!("folder/{cwd}"))
        .w_full()
        .center_y()
        .gap(4.0)
        .pl(6.0)
        .pr(4.0)
        .hover_group();
    let header = if naming {
        header.child(menus::name_field(
            t,
            s,
            "Folder name",
            crate::format::folder_name(Some(&cwd)),
            true,
        ))
    } else {
        header.child(title_button(s, group))
    };
    let header = header.children(crate::extensions::folder_items(s, &cwd));
    let folder_menu = menus::is_open_on(s, &Target::Folder(cwd.clone()));
    let header = if group.cwd == LOOSE {
        header
    } else {
        let button = menus::button(
            t,
            format!("folder/{cwd}/menu"),
            &format!("Actions for {}", group.name),
            ICON_SM,
        )
        // A mouse shows it on hover, a finger always has it, and it stays while its menu is open (web's
        // `aria-expanded:opacity-100`).
        .group_opacity(if touch || folder_menu { 1.0 } else { 0.0 }, 1.0);
        let trigger = menus::trigger(s, Target::Folder(cwd.clone()), button);
        // While the name is typed web draws no `⋯`. Here it stays, unseen: it is where the menu that asked for the
        // field returned the keyboard, and taking it out from under that moves the keyboard off the field.
        header.child(if naming {
            trigger.opacity(0.0).a11y_hidden()
        } else {
            trigger
        })
    };
    header.hover_fill(t.raised.alpha(0.5))
}

/// The press that folds the folder: the chevron, the folder in its hue, the name with the search's hits and how many.
fn title_button(s: &State, group: &Head) -> El {
    let t = &s.theme;
    let cwd = group.cwd.clone();
    let folder_ink = group.color.map_or(t.faint, |color| color.role(t));
    let mut line = row()
        .key(format!("folder/{cwd}/fold"))
        .role("button")
        .label(format!("{} {}", group.name, group.count))
        .expanded(!group.folded)
        .grow(1.0)
        .min_w(0.0)
        .py(6.0)
        .gap(6.0)
        .center_y()
        .focusable(true)
        .keyboard_focus_only()
        .press_on_return()
        .on_press(move |s: &mut State| layout::toggle_fold(s, &cwd))
        .child(
            icon(
                if group.folded {
                    &CHEVRON_RIGHT
                } else {
                    &CHEVRON_DOWN
                },
                CHEVRON,
            )
            .color(t.faint),
        )
        .child(icon(&FOLDER, FOLDER_ICON).color(folder_ink))
        .child(
            match_text::view(t, &group.name, &group.ranges, type_::CODE, t.ink)
                .max_lines(1)
                .shrink()
                .min_w(0.0),
        )
        .child(
            text(group.count.to_string())
                .font(type_::META)
                .color(t.faint),
        );
    if group.cwd != LOOSE {
        line = line.help(group.cwd.clone());
    }
    if group.folded
        && let Some(marked) = group
            .marked
            .and_then(|id| s.rows.iter().find(|row| row.id == id))
    {
        line = line.child(state_mark::view(t, marked));
    }
    line
}

/// Whether a folder has "5 more" or "Less" under its open sessions: a search that has something typed shows all of
/// them and has neither (an open field with nothing in it is not a search, as web's `filtering` says).
pub fn paged(total: usize, filtering: bool) -> bool {
    !filtering && total > FOLDER_PAGE
}

/// "5 more" and "Less" under a folder's `open` sessions of `total`.
pub fn pages(t: &Theme, cwd: &str, total: usize, open: usize) -> El {
    let button = |key: &str, mark: &'static rune::Icon, label: String, to: usize| {
        let target = cwd.to_owned();
        row()
            .key(format!("folder/{cwd}/{key}"))
            .role("button")
            .label(label.clone())
            .grow(1.0)
            .px(8.0)
            .py(4.0)
            .gap(6.0)
            .justify_center()
            .center_y()
            .hover_fill(t.raised)
            .focusable(true)
            .keyboard_focus_only()
            .press_on_return()
            .on_press(move |s: &mut State| set_count(s, &target, to))
            .child(icon(mark, CHEVRON).color(t.muted))
            .child(text(label).font(type_::META).color(t.muted))
    };
    let more = (open < total).then(|| {
        let step = FOLDER_PAGE.min(total - open);
        button(
            "more",
            &CHEVRON_DOWN,
            format!("{step} more"),
            open + FOLDER_PAGE,
        )
    });
    let less =
        (open > FOLDER_PAGE).then(|| button("less", &CHEVRON_UP, "Less".to_owned(), FOLDER_PAGE));
    row()
        .w_full()
        .gap(4.0)
        .py(2.0)
        .children(more)
        .children(less)
}

/// How many of a folder's sessions are open now: kept, as web's `sidebarFolderShown`, between runs. A folder back at
/// one page keeps no entry.
pub fn set_count(s: &mut State, cwd: &str, count: usize) {
    if count == FOLDER_PAGE {
        s.sessions.counts.remove(cwd);
    } else {
        s.sessions.counts.insert(cwd.to_owned(), count);
    }
    s.prefs.set_folder_shown(&s.sessions.counts);
}
