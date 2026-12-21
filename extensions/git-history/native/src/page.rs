//! The Git history page (web's `git-history-page.tsx`, `history-toolbar.tsx`, `history-list.tsx`,
//! `history-row.tsx` and `keys.ts`): the branch and Refresh, the uncommitted changes and the commits, newest
//! first, and the page's keys. The list stays mounted under an open commit, so it comes back where it was.

use std::borrow::Cow;

use pi_durable_agent_native_sdk::rune::{
    El, GrowthSpec, Key, KeyEvent, ScrollSpec, col, el, icon, row, text,
};
use pi_durable_agent_native_sdk::rune_kit::ButtonVariant;
use pi_durable_agent_native_sdk::text_button;
use pi_durable_agent_native_sdk::theme::{Theme, text as type_, text::medium};
use pi_durable_agent_native_sdk::{PageCx, alert, format, icon_button};

use super::*;

/// A row: `py-2` around a title line and a meta line, and its border.
const ROW: f32 = 53.0;
/// The commits a folder remembers as opened: enough for the 200 the list can load, plus a branch's worth.
const SEEN_KEPT: usize = 500;
/// The "Load older commits" button's key.
const MORE: &str = "git-history-more";

fn row_key(target: &str) -> String {
    format!("git-history-row/{target}")
}

/// Puts the keyboard on `target`'s row, scrolled into the list's view: focus alone does not scroll, and a row
/// outside the view may not be built yet.
pub(crate) fn focus_row(tx: &mut Tx, target: &str) {
    tx.scroll_into_view(row_key(target));
    tx.focus_when_shown(row_key(target), true);
}

fn viewed_pref(repo: &str) -> String {
    format!("extension.{FOLDER}.viewed.{repo}")
}

fn seen_pref(repo: &str) -> String {
    format!("extension.{FOLDER}.seen.{repo}")
}

/// Row `i`'s target: the working tree first when it has changes, then the commits.
fn target_at(history: &History, i: usize) -> Option<&str> {
    let working = usize::from(history.changes > 0);
    if i < working {
        Some(WORKING)
    } else {
        history
            .commits
            .get(i - working)
            .map(|commit| commit.hash.as_str())
    }
}

/// The rows in the order they are drawn: the working tree first when it has changes, then the commits.
fn targets(history: &History) -> Vec<String> {
    (history.changes > 0)
        .then(|| WORKING.to_owned())
        .into_iter()
        .chain(history.commits.iter().map(|commit| commit.hash.clone()))
        .collect()
}

/// What the list's arrows stop on, by key: the rows, then "Load older commits" while it can load more.
fn stops(history: &History, limit: usize) -> Vec<String> {
    targets(history)
        .iter()
        .map(|target| row_key(target))
        .chain((history.more && limit < MOST).then(|| MORE.to_owned()))
        .collect()
}

/// The row `by` steps from `from`, wrapping at the ends: neither arrow is a dead end. With no row in focus, the
/// first going down and the last going up.
fn next_row<'a>(rows: &'a [String], from: Option<&str>, by: isize) -> Option<&'a String> {
    if rows.is_empty() {
        return None;
    }
    let len = rows.len() as isize;
    Some(
        match from.and_then(|from| rows.iter().position(|row| row == from)) {
            None => &rows[if by > 0 { 0 } else { rows.len() - 1 }],
            Some(at) => &rows[(at as isize + by).rem_euclid(len) as usize],
        },
    )
}

/// `target` first in the folder's read list, kept to `SEEN_KEPT`.
fn with_seen(seen: &[String], target: &str) -> Vec<String> {
    std::iter::once(target.to_owned())
        .chain(seen.iter().filter(|each| *each != target).cloned())
        .take(SEEN_KEPT)
        .collect()
}

fn save_seen<S: Host>(s: &S, repo: &str, seen: &[String]) {
    s.set_pref(&seen_pref(repo), Value::from(seen.to_vec()).to_string());
}

/// Opens the page on the list, or on `target` over it.
pub(crate) fn open<S: Host>(s: &mut S, tx: &mut Tx, target: Option<String>) {
    if s.session().is_none() {
        return;
    }
    let repo = s.cwd().map_or_else(
        || format!("session-{}", s.session().unwrap_or(0)),
        str::to_owned,
    );
    let seen: Vec<String> = s
        .pref(&seen_pref(&repo))
        .and_then(|stored| serde_json::from_str(&stored).ok())
        .unwrap_or_default();
    let viewed = s.pref(&viewed_pref(&repo));
    s.bring_page(FOLDER);
    let held = held_mut(s);
    let fresh = held.place == Place::Closed;
    held.place = Place::List;
    held.reword = None;
    if fresh {
        held.repo = repo;
        held.seen = seen;
        held.viewed = viewed;
        held.limit = FIRST_PAGE;
        held.older_from = None;
        // A target asked for lands the keyboard there, not on the list.
        held.landed = target.is_some();
        read(s);
    } else if target.is_none() {
        let back = held.viewed.clone();
        if let Some(back) = back {
            focus_row(tx, &back);
        }
    }
    if let Some(target) = target {
        open_commit(s, tx, target);
    }
}

/// Back to the conversation, the caret in the composer.
pub(crate) fn close<S: Host>(s: &mut S, tx: &mut Tx) {
    let held = held_mut(s);
    held.place = Place::Closed;
    held.diff = None;
    held.reword = None;
    tx.focus_when_shown("draft", false);
}

/// Reads the list again, as many commits as it shows.
pub(crate) fn read<S: Host>(s: &mut S) {
    let Some(id) = s.session() else {
        return;
    };
    let actions = s.actions();
    let held = held_mut(s);
    held.loading = true;
    let limit = held.limit;
    held.histories.request(actions, move |actions| {
        let args = Value::from(serde_json::Map::from_iter([(
            "limit".to_owned(),
            Value::from(limit),
        )]));
        (id, call(&actions, "history", id, &args))
    });
}

/// Refresh: the list, and the open target with it, since a commit a reword moved is read again.
fn refresh<S: Host>(s: &mut S, tx: &mut Tx) {
    read(s);
    if let Place::Commit(target) = held_mut(s).place.clone() {
        open_commit(s, tx, target);
    }
}

fn more<S: Host>(s: &mut S, _: &mut Tx) {
    let held = held_mut(s);
    held.limit = (held.limit + PAGE_STEP).min(MOST);
    held.older_from = held
        .history
        .as_ref()
        .and_then(|history| history.commits.last())
        .map(|commit| commit.hash.clone());
    read(s);
}

/// Opens `target` over the list, marks it read and makes it the row the list rings.
pub(crate) fn open_commit<S: Host>(s: &mut S, tx: &mut Tx, target: String) {
    let held = held_mut(s);
    let seen = with_seen(&held.seen, &target);
    let repo = held.repo.clone();
    held.seen = seen.clone();
    held.viewed = Some(target.clone());
    held.place = Place::Commit(target.clone());
    s.set_pref(&viewed_pref(&repo), target.clone());
    save_seen(s, &repo, &seen);
    detail::read(s, target);
    tx.focus_when_shown(detail::TITLE, false);
}

/// Takes a commit back out of the folder's read list; the ring stays.
fn unread<S: Host>(s: &mut S, target: &str) {
    let held = held_mut(s);
    held.seen.retain(|each| each != target);
    let (repo, seen) = (held.repo.clone(), held.seen.clone());
    save_seen(s, &repo, &seen);
}

pub(crate) fn poll<S: Host>(s: &mut S, tx: &mut Tx) -> bool {
    let session = s.session();
    let in_front = s.front_page() == Some(FOLDER);
    let held = held_mut(s);
    let mut changed = false;
    // Another page came to the front: this one closes, so closing that one shows the conversation.
    if held.place != Place::Closed && !in_front {
        held.place = Place::Closed;
        held.diff = None;
        held.reword = None;
        changed = true;
    }
    if let Some((from, answer)) = held.histories.take()
        && Some(from) == session
    {
        held.loading = false;
        match answer {
            Ok(history) => {
                held.history = Some(history);
                held.issue = None;
            }
            Err(error) => held.issue = Some(error),
        }
        // The list opens with the keyboard on a row: the one it rings, else its first.
        if !held.landed
            && held.place == Place::List
            && let Some(history) = &held.history
        {
            held.landed = true;
            let drawn = targets(history);
            let landing = held
                .viewed
                .as_ref()
                .filter(|viewed| drawn.contains(viewed))
                .or(drawn.first());
            if let Some(landing) = landing {
                focus_row(tx, landing);
            }
        }
        // "Load older commits" hands the keyboard to the first commit it brought in, drawn where it stood.
        if let Some(last) = held.older_from.take()
            && held.place == Place::List
            && let Some(first) = held.history.as_ref().and_then(|history| {
                let at = history
                    .commits
                    .iter()
                    .position(|commit| commit.hash == last)?;
                history.commits.get(at + 1)
            })
        {
            focus_row(tx, &first.hash);
        }
        changed = true;
    }
    changed | detail::poll(s, tx)
}

/// The page's keys (web's `pageStep`): the arrows over the list's rows or the open diff, Escape out of either.
/// A field, a form or anything nearer the focus that takes the key keeps it.
fn press<S: Host>(s: &mut S, event: &KeyEvent, tx: &mut Tx) -> bool {
    let mods = &event.mods;
    if mods.ctrl || mods.alt || mods.cmd || mods.logo || mods.shift || tx.text_focused() {
        return false;
    }
    let Some(held) = held(s) else {
        return false;
    };
    let by = match event.key {
        Key::Down => 1,
        Key::Up => -1,
        Key::Escape => 0,
        _ => return false,
    };
    match held.place.clone() {
        Place::Closed => false,
        Place::List if by == 0 => {
            close(s, tx);
            true
        }
        Place::List => {
            let drawn = held
                .history
                .as_ref()
                .map(|history| stops(history, held.limit))
                .unwrap_or_default();
            let from = tx.focused().map(str::to_owned);
            if let Some(next) = next_row(&drawn, from.as_deref(), by) {
                tx.scroll_into_view(next.clone());
                tx.focus_when_shown(next.clone(), true);
            }
            true
        }
        Place::Commit(target) if by == 0 => {
            held_mut(s).place = Place::List;
            held_mut(s).reword = None;
            focus_row(tx, &target);
            true
        }
        Place::Commit(_) => {
            detail::scroll(s, tx, by);
            true
        }
    }
}

/// Every key while nothing has the keyboard: the page is reached from the header, and a press on a row with the
/// pointer does not take it.
pub(crate) fn key<S: Host>(s: &mut S, event: &KeyEvent, tx: &mut Tx) -> bool {
    tx.focused().is_none() && press(s, event, tx)
}

pub(crate) fn view<S: Host>(s: &S, cx: &PageCx, layer: &mut Vec<El>) -> Option<El> {
    let held = held(s)?;
    if held.place == Place::Closed {
        return None;
    }
    let t = s.theme();
    let detail = matches!(held.place, Place::Commit(_));
    Some(
        col()
            .key("git-history-page")
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .fill(t.canvas)
            .on_layout(|s: &mut S, rect: [f32; 4]| detail::resized(s, [rect[2], rect[3]]))
            // Escape before the focused control: the file tree would take it to clear its selection.
            .on_key_preview(|s: &mut S, event: &KeyEvent, tx: &mut Tx| {
                event.key == Key::Escape && press(s, event, tx)
            })
            .on_key(press::<S>)
            .child(list::<S>(t, held).hidden(detail))
            .children(detail.then(|| detail::view(s, cx, layer))),
    )
}

/// Web's outline action on the page: a border, the ghost's hover.
pub(crate) fn page_button(t: &Theme, label: &str) -> El {
    text_button::plain(label, ButtonVariant::Outline).build(t.kit())
}

fn toolbar<S: Host>(t: &Theme, held: &GitHistory) -> El {
    let upstream = held.history.as_ref().and_then(|history| {
        let upstream = history.upstream.as_ref()?;
        Some(
            text(format!("↑{} ↓{}", history.ahead, history.behind))
                .font(type_::CODE)
                .color(t.muted)
                .h(16.0)
                .px(6.0)
                .border(1.0, t.edge)
                .help(format!("{upstream} as of the last fetch")),
        )
    });
    let refresh = icon_button::view(
        t,
        "git-history-refresh",
        "Refresh history",
        &REFRESH,
        icon_button::ICON_SM,
        None,
    )
    .opacity(if held.loading { 0.4 } else { 1.0 })
    .on_press(|s: &mut S, tx: &mut Tx| {
        if !held_mut(s).loading {
            refresh(s, tx);
        }
    });
    row()
        .w_full()
        .min_h(36.0)
        .px(12.0)
        .py(6.0)
        .gap(8.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.edge_soft)
        // No branch: the header's git-branch badge already names it.
        .children(upstream)
        .child(el().grow(1.0))
        .child(refresh)
}

fn list<S: Host>(t: &Theme, held: &GitHistory) -> El {
    let count = held
        .history
        .as_ref()
        .map_or(0, |history| targets(history).len());
    let rows = col().w_full().growth(GrowthSpec::default()).virtual_rows(
        count,
        ROW,
        |s: &S, i| {
            Cow::Owned(
                crate::held(s)
                    .and_then(|held| held.history.as_ref())
                    .and_then(|history| target_at(history, i))
                    .map_or_else(|| format!("git-history-row/#{i}"), row_key),
            )
        },
        |s: &S, i| {
            crate::held(s)
                .and_then(|held| Some((held, held.history.as_ref()?)))
                .map_or_else(el, |(held, history)| history_row::<S>(s, held, history, i))
        },
    );
    let empty = held
        .history
        .as_ref()
        .is_some_and(|history| history.commits.is_empty() && history.changes == 0);
    let more = held
        .history
        .as_ref()
        .filter(|history| history.more)
        .map(|_| {
            let last = held.limit >= MOST;
            let label = if last {
                "Showing the newest 200 commits"
            } else if held.loading {
                "Loading older commits…"
            } else {
                "Load older commits"
            };
            // A row like the commits', not a boxed button: centred, and whole when scrolled to.
            let line = row().key(MORE).w_full().h(ROW).gap(6.0).center();
            if last {
                return line.child(text(label).font(type_::INTERFACE).color(t.faint));
            }
            line.role("button")
                .label(label)
                .child(icon(&CHEVRON_DOWN, 14.0).color(t.muted))
                .child(text(label).font(type_::INTERFACE).color(t.muted))
                .hover_fill(t.raised)
                .focusable(true)
                .keyboard_focus_only()
                .focus_ring(2.0, -2.0, t.accent)
                .press_on_return()
                .on_press(|s: &mut S, tx: &mut Tx| {
                    if !held_mut(s).loading {
                        more(s, tx);
                    }
                })
        });
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(toolbar::<S>(t, held))
        .child(
            col()
                .key("git-history-list")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .children(
                    held.issue
                        .as_deref()
                        .map(|issue| alert::view(t, issue).w_full()),
                )
                .children((held.history.is_none() && held.loading).then(|| {
                    text("Reading Git history…")
                        .font(type_::INTERFACE)
                        .color(t.muted)
                        .padding(16.0)
                }))
                .child(rows)
                .children(empty.then(|| {
                    text("No commits or uncommitted changes yet.")
                        .font(type_::INTERFACE)
                        .color(t.muted)
                        .padding(16.0)
                }))
                .children(more),
        )
}

/// Row `i` of the list: the whole row opens it; a commit read before keeps a tick that takes it back.
fn history_row<S: Host>(s: &S, held: &GitHistory, history: &History, i: usize) -> El {
    let t = s.theme();
    let working = usize::from(history.changes > 0);
    let (target, title, detail, at, marker) = if i < working {
        (
            WORKING.to_owned(),
            "Uncommitted changes".to_owned(),
            format!("{} files changed", history.changes),
            None,
            None,
        )
    } else {
        let Some(commit) = history.commits.get(i - working) else {
            return el();
        };
        let marker = if commit.remote {
            Some((&ARROW_DOWN, t.info, "Not pulled"))
        } else if commit.unpushed {
            Some((&ARROW_UP, t.ok, "Not pushed"))
        } else {
            None
        };
        let title = if commit.subject.is_empty() {
            "(no message)".to_owned()
        } else {
            commit.subject.clone()
        };
        (
            commit.hash.clone(),
            title,
            format!(
                "{} · {} · {}",
                commit.short,
                commit.author,
                format::ago(commit.at, s.now())
            ),
            Some(commit.at),
            marker,
        )
    };
    let viewed = held.viewed.as_deref() == Some(target.as_str());
    let seen = held.seen.contains(&target);
    let opened = target.clone();
    let tick = seen.then(|| {
        let back = target.clone();
        icon_button::with(
            t,
            &format!("git-history-unread/{target}"),
            "Mark as not read",
            icon(&CHECK, 14.0).color(t.ok),
            icon_button::ICON_SM,
            None,
        )
        .on_press(move |s: &mut S| unread(s, &back))
    });
    row()
        .key(row_key(&target))
        .role("button")
        .label(title.clone())
        .w_full()
        .h(ROW)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.edge_soft)
        .children(viewed.then(|| {
            el().absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .border(1.0, t.accent)
                .a11y_hidden()
        }))
        .hover_fill(t.raised)
        .focusable(true)
        .keyboard_focus_only()
        // Web's `ring-inset`: drawn outside, the list's scroll would cut the first row's top.
        .focus_ring(2.0, -2.0, t.accent)
        .press_on_return()
        .on_press(move |s: &mut S, tx: &mut Tx| open_commit(s, tx, opened.clone()))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(2.0)
                .child(
                    row()
                        .gap(6.0)
                        .center_y()
                        .min_w(0.0)
                        .children(
                            marker.map(|(mark, color, words)| {
                                icon(mark, 12.0).color(color).label(words)
                            }),
                        )
                        .child(
                            text(title)
                                .font(medium(type_::INTERFACE))
                                .color(t.ink)
                                .truncate()
                                .shrink()
                                .min_w(0.0),
                        ),
                )
                .child({
                    let line = text(detail)
                        .font(type_::CODE)
                        .color(t.faint)
                        .truncate()
                        .min_w(0.0);
                    match at {
                        Some(at) => line.help(format::moment(at)),
                        None => line,
                    }
                }),
        )
        .children(tick)
        .child(icon(&CHEVRON_RIGHT, 16.0).color(t.faint))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(rows: &[&str]) -> Vec<String> {
        rows.iter().map(|row| (*row).to_owned()).collect()
    }

    #[test]
    fn the_arrows_wrap_at_both_ends_and_start_from_an_end_with_no_row_in_focus() {
        let rows = keys(&["working", "a", "b"]);
        assert_eq!(
            next_row(&rows, Some("b"), 1).map(String::as_str),
            Some("working")
        );
        assert_eq!(
            next_row(&rows, Some("working"), -1).map(String::as_str),
            Some("b")
        );
        assert_eq!(next_row(&rows, Some("a"), 1).map(String::as_str), Some("b"));
        assert_eq!(
            next_row(&rows, None, 1).map(String::as_str),
            Some("working")
        );
        assert_eq!(
            next_row(&rows, Some("gone"), -1).map(String::as_str),
            Some("b")
        );
        assert_eq!(next_row(&[], None, 1), None);
    }

    #[test]
    fn the_working_tree_leads_the_rows_only_while_it_has_changes() {
        let commit = |hash: &str| Commit {
            hash: hash.to_owned(),
            short: hash.to_owned(),
            subject: String::new(),
            body: String::new(),
            author: String::new(),
            at: 0.0,
            unpushed: false,
            remote: false,
        };
        let mut history = History {
            upstream: None,
            ahead: 0,
            behind: 0,
            changes: 2,
            commits: vec![commit("a1"), commit("b2")],
            more: false,
        };
        assert_eq!(targets(&history), keys(&["working", "a1", "b2"]));
        history.changes = 0;
        assert_eq!(targets(&history), keys(&["a1", "b2"]));
        assert_eq!(
            stops(&history, FIRST_PAGE),
            keys(&["git-history-row/a1", "git-history-row/b2"])
        );
        history.more = true;
        assert_eq!(
            stops(&history, FIRST_PAGE),
            keys(&["git-history-row/a1", "git-history-row/b2", MORE])
        );
        assert_eq!(stops(&history, MOST).len(), 2);
    }

    #[test]
    fn a_commit_opened_goes_first_once_and_the_list_keeps_its_cap() {
        let seen = keys(&["a", "b", "c"]);
        assert_eq!(with_seen(&seen, "b"), keys(&["b", "a", "c"]));
        assert_eq!(with_seen(&seen, "d"), keys(&["d", "a", "b", "c"]));
        let full: Vec<String> = (0..SEEN_KEPT).map(|i| i.to_string()).collect();
        let next = with_seen(&full, "new");
        assert_eq!((next.len(), next[0].as_str()), (SEEN_KEPT, "new"));
        assert!(!next.contains(&(SEEN_KEPT - 1).to_string()));
    }
}
