//! A session's row (web's `session-row.tsx`): its mark, its title with the search's hits, the extensions' marks, how
//! long ago, and the `⋯` that
//! opens its menu. A mouse shows the menu button in the place of the time while the pointer is on the row; a finger
//! has no hover, so there the button is always there and the time is not.

use rune::{El, PointerPress, Tx, row, text};

use super::{Target, menus};
use crate::protocol::SessionSummary;
use crate::stream::open;
use crate::theme::{Theme, text as type_};
use crate::ui::icon_button::{self, ICON};
use crate::ui::icons::ELLIPSIS;
use crate::ui::{match_text, state_mark};
use crate::{State, format};

/// One line of `text-ui` between `py-2` paddings.
pub const HEIGHT: f32 = 37.0;

/// Pressing a row opens its session and ends a search, as web's `openRow`, and hands the keyboard to its composer:
/// the composer does not take it on its own under a finger, but a picked session is one to write in.
pub fn open_from_list(s: &mut State, tx: &mut Tx, id: u64) {
    super::search::stop(s);
    open(s, id);
    tx.focus_when_shown("draft", false);
}

/// `ranges`: the characters of its title the search matched; `working`: how many sessions started from it work.
pub fn view(
    s: &State,
    session: &SessionSummary,
    ranges: &[(usize, usize)],
    working: usize,
    touch: bool,
    holding: Option<u64>,
) -> El {
    let t = &s.theme;
    let id = session.id;
    let key = format!("row/{id}");
    let is_open = s.current == Some(id) || holding == Some(id);
    let menu_open = menus::is_open_on(s, &Target::Session(id));
    let title = session.title.as_deref().unwrap_or("New session");
    let time = session.active_at.map(|at| format::ago(at, s.now));

    let hit = row()
        .key(format!("row/{id}/open"))
        .role("button")
        // What is read out holds what is seen (the title and the age), so a voice can say what it sees.
        .label(match &time {
            Some(time) => format!("{title}, {time}"),
            None => title.to_owned(),
        })
        .grow(1.0)
        .min_w(0.0)
        .px(8.0)
        .py(8.0)
        .gap(8.0)
        .center_y()
        .focusable(true)
        .keyboard_focus_only()
        .press_on_return()
        .on_press(move |s: &mut State, tx: &mut Tx| open_from_list(s, tx, id))
        .child(state_mark::view_with(t, session, working))
        .child(
            match_text::view(t, title, ranges, type_::UI, t.ink)
                .max_lines(1)
                .grow(1.0)
                .shrink()
                .min_w(0.0),
        )
        .children(crate::extensions::session_row(
            s,
            &crate::extensions::row_of(session),
        ))
        .child(time_slot(t, time, touch || menu_open));

    let actions = icon_button::on_raised(
        t,
        &format!("row/{id}/menu"),
        &format!("Actions for {title}"),
        &ELLIPSIS,
        ICON,
    )
    // On a fine pointer the button is there while the pointer is on the row, or its menu is open.
    .group_opacity(if touch || menu_open { 1.0 } else { 0.0 }, 1.0);
    let actions = menus::trigger(s, Target::Session(id), actions)
        // The anchor the menu wraps its trigger in is what sits in the row, so it is that which floats at the end.
        .pin(None, Some((HEIGHT - ICON) / 2.0), Some(4.0), None);

    let entry = row()
        .key(key)
        .w_full()
        .center_y()
        .hover_group()
        .on_secondary_press(move |s: &mut State, _: PointerPress, _: &mut Tx| {
            menus::open(s, Target::Session(id));
        })
        .child(hit)
        .child(actions);
    if is_open {
        entry.fill(t.raised)
    } else {
        entry.hover_fill(t.raised.alpha(0.5))
    }
}

/// The time, which the button takes the place of while it shows: it keeps its room, so the title does not move.
fn time_slot(t: &Theme, time: Option<String>, covered: bool) -> El {
    let slot = row().min_w(28.0).justify_end();
    match time {
        Some(time) => slot.child(
            text(time)
                .font(type_::META)
                .color(t.faint)
                .group_opacity(if covered { 0.0 } else { 1.0 }, 0.0),
        ),
        None => slot,
    }
}
