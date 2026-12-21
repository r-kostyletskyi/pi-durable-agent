//! Web's `sidebar.focus`: the keyboard on the open session's row. Up and Down open the session above or below while
//! the row keeps the keyboard; Return hands it to the composer. The rows are the list's, or the rail's when the
//! sidebar is folded.

use rune::{El, Key, KeyEvent, Tx};

use super::{listing, listing_of, rail_rows};
use crate::State;
use crate::folders::holding_row;
use crate::stream::open;

fn row_key(s: &State, id: u64) -> String {
    if s.shell.collapsed {
        format!("rail/{id}")
    } else {
        format!("row/{id}/open")
    }
}

/// The session a focused row opens: `row/{id}/open` in the list, `rail/{id}` in the rail.
pub fn row_of(key: &str) -> Option<u64> {
    key.strip_prefix("rail/")
        .or_else(|| key.strip_prefix("row/")?.strip_suffix("/open"))?
        .parse()
        .ok()
}

/// The rows in the order they are drawn, so a step follows the filters, the folds and the pages opened.
fn visible(s: &State) -> Vec<u64> {
    if s.shell.collapsed {
        rail_rows(s)
    } else {
        listing::visible(&listing_of(s))
    }
}

/// Web's `stepTo`: the row after the open one, wrapping; the first or the last when the open one has no row.
fn step(s: &mut State, tx: &mut Tx, by: isize) {
    let rows = visible(s);
    let at = holding_row(s.current, &s.rows).or(s.current);
    let index = match rows.iter().position(|id| Some(*id) == at) {
        Some(index) => (index as isize + by).rem_euclid(rows.len() as isize) as usize,
        None if by > 0 => 0,
        None => rows.len().saturating_sub(1),
    };
    if let Some(&id) = rows.get(index) {
        open(s, id);
        // The list and the rail build only the rows near the screen: a wrap to the far end reveals the row, and
        // the keyboard goes to it once it is built.
        tx.scroll_into_view(if s.shell.collapsed {
            format!("rail/{id}")
        } else {
            format!("list/row/{id}")
        });
        tx.focus_when_shown(row_key(s, id), true);
    }
}

pub fn start(s: &mut State, tx: &mut Tx) {
    let at = holding_row(s.current, &s.rows).or(s.current);
    match at.filter(|id| visible(s).contains(id)) {
        Some(id) => tx.focus(row_key(s, id), true),
        None => step(s, tx, 1),
    }
}

/// The keys of a focused row: on the list and on the rail.
pub fn keys(list: El) -> El {
    list.on_key(|s: &mut State, ev: &KeyEvent, tx: &mut Tx| {
        let Some(focused) = tx.focused().and_then(row_of) else {
            return false;
        };
        if ev.mods != rune::Mods::default() {
            return false;
        }
        match ev.key {
            Key::Down | Key::Up => step(s, tx, if ev.key == Key::Down { 1 } else { -1 }),
            Key::Enter => {
                open(s, focused);
                tx.focus("draft", true);
            }
            _ => return false,
        }
        true
    })
}
