//! The head of the session list (web's `sidebar-header.tsx`): Home, the title, the extensions' filters, the archive
//! switch, Search, New session, and Collapse in the column or Close in the drawer. Folded to the rail it is the one button that opens it again.

use rune::{Current, El, Tx, el, icon, row, text};

use super::sessions::search;
use super::{folder_picker, state};
use crate::State;
use crate::stream::leave;
use crate::theme::{HEADER, SIDEBAR_HEADER, text as type_, text::medium};
use crate::ui::icon_button::{self, ICON_SM};
use crate::ui::icons::{
    ARCHIVE, ARROW_LEFT, LOGO_PI, LOGO_TILE, PANEL_LEFT_CLOSE, PANEL_LEFT_OPEN, PLUS, SEARCH, X,
};

/// Under web's `18rem` the header's icons leave no room for the word, and a clipped one reads worse than none.
const HEADING_FROM: f32 = 288.0;
/// Web's `size-8` Home button, which overhangs its row by 4 points to the left.
const HOME: f32 = 32.0;
/// The mark inside it, web's `size-6`.
const LOGO: f32 = 24.0;
const HOME_OVERHANG: f32 = 4.0;
/// The accent line under Home while it is the page.
const UNDERLINE: f32 = 2.0;

/// Where the list sits: beside the conversation, or over it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Column,
    Drawer,
}

/// `lights`: the width the window's own buttons take at its leading edge; `width` the list's.
pub fn view(s: &State, lights: f32, width: f32, place: Place) -> El {
    let t = &s.theme;
    // Web's `px-3` with the Home button overhanging 4 points. The window's own buttons are cleared by a gap
    // before Home alone: the controls stay where web puts them, at the right.
    let header = row()
        .key("sidebar-header")
        .w_full()
        .h(SIDEBAR_HEADER)
        .pl(12.0 - HOME_OVERHANG)
        .pr(12.0)
        .gap(8.0)
        .center_y()
        .window_drag();
    let on_home = s.current.is_none();
    let (tile, pi) = t.logo();
    // Web's `<img src="/favicon.png" className="size-6">`.
    let mark = el()
        .w(LOGO)
        .h(LOGO)
        .child(icon(&LOGO_TILE, LOGO).color(tile))
        .child(icon(&LOGO_PI, LOGO).color(pi).absolute(0.0, 0.0));
    let home = icon_button::with(t, "home", "Home", mark, HOME, None)
        .help("Home: every session")
        .on_press(|s: &mut State| leave(s))
        .children(on_home.then(|| {
            el().a11y_hidden()
                .pin(Some(0.0), None, Some(0.0), Some(0.0))
                .h(UNDERLINE)
                .fill(t.accent)
        }));
    let home = if on_home {
        home.current(Current::Page)
    } else {
        home
    };
    let heading = (width >= HEADING_FROM).then(|| {
        text("Sessions")
            .font(medium(type_::UI))
            .color(t.ink)
            .max_lines(1)
    });
    let archived = s.sessions.archived;
    let archive_label = if archived {
        "Back to sessions"
    } else {
        "Show archived sessions"
    };
    let controls = row()
        .gap(4.0)
        .center_y()
        .children(crate::extensions::session_filters(s))
        .child(
            icon_button::view(
                t,
                "archived",
                archive_label,
                if archived { &ARROW_LEFT } else { &ARCHIVE },
                ICON_SM,
                Some(archived),
            )
            .on_press(|s: &mut State| s.sessions.archived = !s.sessions.archived),
        )
        .child(
            icon_button::view(
                t,
                search::BUTTON,
                "Search",
                &SEARCH,
                ICON_SM,
                Some(s.sessions.search.open),
            )
            .on_press(|s: &mut State, tx: &mut Tx| search::start(s, tx)),
        )
        .child(el().w(1.0).h(16.0).mx(4.0).fill(t.edge_soft).a11y_hidden())
        .child(
            icon_button::view(t, "new-session", "New session", &PLUS, ICON_SM, None)
                .on_press(|s: &mut State| folder_picker::open(s)),
        )
        .child(match place {
            Place::Column => icon_button::view(
                t,
                "collapse",
                "Collapse sidebar",
                &PANEL_LEFT_CLOSE,
                ICON_SM,
                None,
            )
            .on_press(|s: &mut State| state::set_collapsed(s, true)),
            Place::Drawer => icon_button::view(t, "close-drawer", "Close", &X, ICON_SM, None)
                .on_press(|s: &mut State| s.shell.drawer.close()),
        });
    header
        // The row's padding and gap already clear 16 points of it, with Home 4 over.
        .children((lights > 0.0).then(|| el().w((lights - 12.0).max(0.0)).a11y_hidden()))
        .child(home)
        .children(heading)
        .child(el().grow(1.0))
        .child(controls)
        .children(search::overlay(s))
}

/// The rail's head: the button that opens the list again, over a rule. The window's own buttons take the
/// rail's whole width, so there the button sits below them.
pub fn rail(s: &State, lights: f32) -> El {
    let t = &s.theme;
    let below = if lights > 0.0 { HEADER } else { 0.0 };
    row()
        .key("sidebar-header")
        .w_full()
        .h(HEADER + below)
        .pt(below)
        .justify_center()
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.edge_soft)
        .window_drag()
        .child(
            icon_button::view(
                t,
                "expand",
                "Expand sidebar",
                &PANEL_LEFT_OPEN,
                ICON_SM,
                None,
            )
            .on_press(|s: &mut State| state::set_collapsed(s, false)),
        )
}
