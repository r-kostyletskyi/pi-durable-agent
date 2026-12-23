//! The header's badge (web's `web/badge.tsx`): `+added −deleted ↑ahead ↓behind`, which opens or closes the page, and Push
//! or Pull beside it, asked for in a popover that also says what Git refused.

use pi_durable_agent_native_sdk::rune::{Color, El, col, icon, row, text};
use pi_durable_agent_native_sdk::rune_kit::{Placement, Popover};
use pi_durable_agent_native_sdk::spinner::spinner;
use pi_durable_agent_native_sdk::theme::{Theme, text as type_, text::tabular};
use pi_durable_agent_native_sdk::{alert, icon_button, text_button};

use super::*;

/// The server watches the working tree and moves `revision` on a change; this slow read only keeps it watching.
const POLL_S: f64 = 60.0;
/// Web's `PopoverContent size="panel"`: `w-64 p-3`.
const PANEL: f32 = 256.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Direction {
    Push,
    Pull,
}

/// Push while there is something to push, else Pull while there is something to pull, else nothing.
fn direction(stats: &Stats) -> Option<Direction> {
    stats.upstream.as_ref()?;
    if stats.ahead > 0 {
        Some(Direction::Push)
    } else if stats.behind > 0 {
        Some(Direction::Pull)
    } else {
        None
    }
}

/// A push needs nothing incoming: a behind or diverged branch is reconciled in Git first.
fn can_sync(stats: &Stats, direction: Direction) -> bool {
    direction == Direction::Pull || stats.behind == 0
}

/// What the arrows count: against the main checkout's branch in a linked worktree, else the upstream; `None`
/// without either.
fn compared(stats: &Stats) -> Option<(u64, u64)> {
    match &stats.worktree {
        Some(base) => Some((base.ahead, base.behind)),
        None => stats.upstream.as_ref().map(|_| (stats.ahead, stats.behind)),
    }
}

/// Web's title on the badge.
fn description(stats: &Stats) -> String {
    let changes = format!("{} added, {} deleted lines", stats.added, stats.deleted);
    let remote = match &stats.upstream {
        None => "No upstream configured".to_owned(),
        Some(upstream) => format!(
            "{} unpushed, {} incoming commits vs {upstream} (last fetch)",
            stats.ahead, stats.behind
        ),
    };
    let commits = match &stats.worktree {
        None => remote.clone(),
        Some(base) => format!(
            "{} own, {} missing commits vs the main checkout's {} (local refs, no fetch)",
            base.ahead, base.behind, base.base
        ),
    };
    let sync = match (&stats.worktree, &stats.upstream) {
        (Some(_), Some(_)) => format!(" Push and pull use {remote}."),
        _ => String::new(),
    };
    format!("{changes} (staged, unstaged and untracked; binary files excluded). {commits}.{sync}")
}

pub(crate) fn poll<S: Host>(s: &mut S, tx: &mut Tx) -> bool {
    let Some(id) = s.session() else {
        return false;
    };
    let reading = (id, s.busy(), s.revision());
    let (actions, now) = (s.actions(), tx.clock());
    let held = held_mut(s);
    // Read again on agent activity, a change the server saw, after a push, and once a minute.
    if held.asked != Some(reading) || now >= held.asked_at + POLL_S {
        held.asked = Some(reading);
        held.asked_at = now;
        held.stats_reads.request(actions, move |actions| {
            (id, call(&actions, "stats", id, &Value::Null))
        });
    }
    tx.wake_at_key(STATS_WAKE, held.asked_at + POLL_S);
    let mut changed = false;
    if let Some((from, answer)) = held.stats_reads.take()
        && from == id
    {
        match answer {
            Ok(stats) => held.stats = stats,
            Err(error) => held.sync = Sync::Failed(error),
        }
        changed = true;
    }
    if let Some((from, answer)) = held.syncs.take()
        && from == id
    {
        match answer {
            Ok(stats) => {
                held.stats = stats;
                held.sync = Sync::Idle;
            }
            Err(error) => held.sync = Sync::Failed(error),
        }
        held.asked = None;
        changed = true;
    }
    changed
}

/// The sync button: the popover asks before anything goes.
fn ask<S: Host>(s: &mut S, _: &mut Tx) {
    let held = held_mut(s);
    let ready = held
        .stats
        .as_ref()
        .and_then(|stats| direction(stats).filter(|&way| can_sync(stats, way)))
        .is_some();
    if ready && held.sync == Sync::Idle {
        held.sync = Sync::Confirm;
    }
}

/// The popover's button: the server rechecks the branch and pushes HEAD, or pulls fast-forward only.
fn sync<S: Host>(s: &mut S, _: &mut Tx) {
    let Some(id) = s.session() else {
        return;
    };
    let actions = s.actions();
    let held = held_mut(s);
    let Some(way) = held.stats.as_ref().and_then(direction) else {
        return;
    };
    held.sync = Sync::Running;
    let name = match way {
        Direction::Push => "push",
        Direction::Pull => "pull",
    };
    held.syncs.request(actions, move |actions| {
        (id, call(&actions, name, id, &Value::Null))
    });
}

/// An arrow and its count, lit by `tone` when it is not zero.
fn arrow(t: &Theme, mark: &'static Icon, count: Option<u64>, tone: Color) -> El {
    let color = if count.is_some_and(|count| count > 0) {
        tone
    } else {
        t.muted
    };
    row()
        .gap(4.0)
        .center_y()
        .child(icon(mark, 12.0).color(color))
        .child(
            text(count.map_or("?".to_owned(), |count| count.to_string()))
                .font(tabular(type_::CODE))
                .color(color),
        )
}

pub(crate) fn view<S: Host>(s: &S, layer: &mut Vec<El>) -> Option<El> {
    s.session()?;
    let held = held(s)?;
    let stats = held.stats.as_ref()?;
    let t = s.theme();
    let compare = compared(stats);
    let changed = stats.added + stats.deleted > 0;
    let numbers = row()
        .key("git-history-badge")
        .role("button")
        .label("Git history")
        .help(description(stats))
        .h(20.0)
        .px(6.0)
        .gap(8.0)
        .center_y()
        .hover_fill(t.raised)
        .focusable(true)
        .keyboard_focus_only()
        .press_on_return()
        // The diff while there is one (its Back leads to the list), else the list; the conversation while it shows.
        .on_press(move |s: &mut S, tx: &mut Tx| {
            toggle(s, tx, changed.then(|| WORKING.to_owned()));
        })
        .child(icon(&GIT_COMPARE, 14.0).color(t.muted))
        .child(
            text(format!("+{}", stats.added))
                .font(tabular(type_::CODE))
                .color(t.ok),
        )
        .child(
            text(format!("−{}", stats.deleted))
                .font(tabular(type_::CODE))
                .color(t.danger),
        )
        .child(
            row()
                .gap(4.0)
                .pl(8.0)
                .center_y()
                .border_sides([0.0, 0.0, 0.0, 1.0], t.edge)
                .child(arrow(t, &ARROW_UP, compare.map(|c| c.0), t.warn))
                .child(arrow(t, &ARROW_DOWN, compare.map(|c| c.1), t.danger_deep)),
        );
    let button = direction(stats).map(|way| sync_button::<S>(t, held, stats, way, layer));
    Some(
        row()
            .h(28.0)
            .px(6.0)
            .gap(8.0)
            .center_y()
            .fill(t.panel)
            .border(1.0, t.edge)
            .child(numbers)
            .children(button),
    )
}

fn sync_button<S: Host>(
    t: &Theme,
    held: &GitHistory,
    stats: &Stats,
    way: Direction,
    layer: &mut Vec<El>,
) -> El {
    let able = can_sync(stats, way);
    let running = held.sync == Sync::Running;
    let (label, word, mark) = match way {
        Direction::Push => ("Push commits", "Push", &ARROW_UP),
        Direction::Pull => ("Pull commits", "Pull", &ARROW_DOWN),
    };
    let lead = if running {
        spinner(12.0, t.accent)
    } else {
        icon(mark, 12.0).color(t.accent)
    };
    let trigger = row()
        .key("git-history-sync")
        .role("button")
        .label(label)
        .help(if able {
            label.to_owned()
        } else {
            "Push needs no incoming commits: pull or rebase in Git first".to_owned()
        })
        .h(20.0)
        .px(6.0)
        .gap(4.0)
        .center_y()
        .border(1.0, t.edge)
        .opacity(if able && !running { 1.0 } else { 0.4 })
        .hover_fill(t.raised)
        .focusable(true)
        .keyboard_focus_only()
        .press_on_return()
        .on_press(ask::<S>)
        .child(lead)
        .child(text(word).font(type_::CODE).color(t.accent));
    let upstream = stats.upstream.as_deref().unwrap_or("upstream");
    let words = match (&held.sync, way) {
        (Sync::Failed(error), _) => alert::view(t, error).grow(1.0).shrink().min_w(0.0),
        (_, Direction::Pull) => question(
            t,
            format!(
                "Pull {upstream} (fast-forward only)? {} incoming commit(s) as of the last fetch.",
                stats.behind
            ),
        ),
        (_, Direction::Push) => {
            question(t, format!("Push {} commit(s) to {upstream}?", stats.ahead))
        }
    };
    let close = icon_button::view(
        t,
        "git-history-sync-close",
        "Close Git message",
        &X,
        16.0,
        None,
    )
    .on_press(|s: &mut S| held_mut(s).sync = Sync::Idle);
    let confirm = (held.sync == Sync::Confirm).then(|| {
        text_button::primary(t, label)
            .build(t.kit())
            .key("git-history-sync-go")
            .mt(12.0)
            .on_press(sync::<S>)
    });
    Popover::new("git-history-sync-popover")
        .label(match way {
            Direction::Push => "Git push",
            Direction::Pull => "Git pull",
        })
        .trigger(trigger)
        .open(matches!(held.sync, Sync::Confirm | Sync::Failed(_)))
        .placement(Placement::BottomEnd)
        .width(PANEL)
        .padding(12.0)
        .close_on_escape(true)
        .focus_return(true)
        .non_blocking_dismiss(true)
        .on_close(|s: &mut S| held_mut(s).sync = Sync::Idle)
        .child(
            col()
                .w_full()
                .child(row().w_full().gap(8.0).child(words).child(close))
                .children(confirm),
        )
        .build(t.kit(), layer)
}

fn question(t: &Theme, words: String) -> El {
    text(words)
        .wrap()
        .font(type_::INTERFACE)
        .color(t.ink)
        .grow(1.0)
        .shrink()
        .min_w(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stats(ahead: u64, behind: u64, upstream: bool) -> Stats {
        Stats {
            added: 0,
            deleted: 0,
            ahead,
            behind,
            upstream: upstream.then(|| "origin/main".to_owned()),
            worktree: None,
        }
    }

    #[test]
    fn push_while_there_is_something_to_push_else_pull_else_nothing() {
        assert_eq!(direction(&stats(2, 0, true)), Some(Direction::Push));
        assert_eq!(direction(&stats(0, 3, true)), Some(Direction::Pull));
        assert_eq!(direction(&stats(0, 0, true)), None);
        // Without an upstream there is nowhere to push to or pull from.
        assert_eq!(direction(&stats(2, 3, false)), None);
        // A diverged branch offers Push, which waits for the incoming commits to be reconciled.
        let diverged = stats(2, 3, true);
        assert_eq!(direction(&diverged), Some(Direction::Push));
        assert!(!can_sync(&diverged, Direction::Push));
        assert!(can_sync(&stats(0, 3, true), Direction::Pull));
    }

    #[test]
    fn the_arrows_count_against_the_main_checkout_in_a_worktree_else_the_upstream() {
        let mut linked = stats(5, 1, true);
        linked.worktree = Some(Comparison {
            base: "main".to_owned(),
            ahead: 2,
            behind: 0,
        });
        assert_eq!(compared(&linked), Some((2, 0)));
        assert_eq!(compared(&stats(5, 1, true)), Some((5, 1)));
        assert_eq!(compared(&stats(5, 1, false)), None);
        assert!(description(&linked).ends_with(
            "vs the main checkout's main (local refs, no fetch). Push and pull use 5 unpushed, 1 incoming commits vs origin/main (last fetch)."
        ));
    }
}
