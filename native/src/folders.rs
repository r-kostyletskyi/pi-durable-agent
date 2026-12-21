//! How the sidebar groups sessions: web's `shared/folders.ts`, `lib/session-folders.ts`, `session-nesting.ts` and
//! `session-order.ts` in Rust, on the cases of `test/session-folders.test.ts`, `session-nesting.test.ts` and
//! `session-order.test.ts`. Pure: what the list shows is a function of the rows, the saved layout and a filter.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::protocol::SessionSummary;

/// The hues a folder's icon may take; each is a `tag_*` role in the theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FolderColor {
    Red,
    Peach,
    Yellow,
    Green,
    Teal,
    Blue,
    Mauve,
    Pink,
}

impl FolderColor {
    /// The `tag-*` role of the hue.
    pub fn role(self, t: &crate::theme::Theme) -> rune::Color {
        match self {
            Self::Red => t.tag_red,
            Self::Peach => t.tag_peach,
            Self::Yellow => t.tag_yellow,
            Self::Green => t.tag_green,
            Self::Teal => t.tag_teal,
            Self::Blue => t.tag_blue,
            Self::Mauve => t.tag_mauve,
            Self::Pink => t.tag_pink,
        }
    }
}

pub const FOLDER_COLORS: [FolderColor; 8] = [
    FolderColor::Red,
    FolderColor::Peach,
    FolderColor::Yellow,
    FolderColor::Green,
    FolderColor::Teal,
    FolderColor::Blue,
    FolderColor::Mauve,
    FolderColor::Pink,
];

impl FolderColor {
    pub fn name(self) -> &'static str {
        match self {
            Self::Red => "red",
            Self::Peach => "peach",
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Teal => "teal",
            Self::Blue => "blue",
            Self::Mauve => "mauve",
            Self::Pink => "pink",
        }
    }
}

/// A name shown instead of the folder's own, and a hue for its icon. The folder on disk is never touched.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FolderLook {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<FolderColor>,
}

/// A heading in `order`: the folders after it, up to the next one, are its own and fold with it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FolderSection {
    pub name: String,
}

/// What the sidebar keeps about its folders, on the server so a phone and a computer show the same list: keyed by
/// the folder's path or the section's id. A folder missing from `order` shows above the ones in it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct FolderLayout {
    pub order: Vec<String>,
    pub collapsed: Vec<String>,
    pub folders: BTreeMap<String, FolderLook>,
    pub sections: BTreeMap<String, FolderSection>,
}

/// Long enough for a project's name, short enough for a sidebar row.
pub const MAX_FOLDER_NAME: usize = 40;
/// Sessions a folder shows before "more", and the step of each "more".
pub const FOLDER_PAGE: usize = 5;
/// The group of sessions that have no folder. A path is absolute, so no real folder is named like this.
pub const LOOSE: &str = "no folder";
/// A section's id in `FolderLayout.order` starts with this; a folder's path is absolute, so the two never meet.
pub const SECTION: &str = "section:";

pub fn is_section(id: &str) -> bool {
    id.starts_with(SECTION)
}

/// Newest activity first, as every list of sessions draws them. A session never worked in has no `active_at` and
/// goes last; equal times keep the order they arrived in (the sort is stable).
pub fn newest_first(left: &SessionSummary, right: &SessionSummary) -> std::cmp::Ordering {
    right
        .active_at
        .unwrap_or(0.0)
        .total_cmp(&left.active_at.unwrap_or(0.0))
}

/// Whether the sidebar leaves this session out: something other than a person started it, from a session that is in
/// the list (`ids`). Judge it against the full list, before any folder, archive or search filter, so a filtered-out
/// parent still hides its children. A child whose parent is gone stays in the list.
fn nested(session: &SessionSummary, ids: &HashSet<u64>) -> bool {
    session.parent.is_some_and(|parent| ids.contains(&parent))
}

fn ids_of(all: &[SessionSummary]) -> HashSet<u64> {
    all.iter().map(|row| row.id).collect()
}

/// The sessions the sidebar can show as rows.
pub fn sidebar_sessions(all: &[SessionSummary]) -> Vec<&SessionSummary> {
    let ids = ids_of(all);
    all.iter().filter(|row| !nested(row, &ids)).collect()
}

/// How many sessions started from each session work now, over the full list: one pass, for every row at once.
pub fn working_counts(all: &[SessionSummary]) -> HashMap<u64, usize> {
    let mut counts = HashMap::new();
    for parent in all
        .iter()
        .filter(|row| row.busy)
        .filter_map(|row| row.parent)
    {
        *counts.entry(parent).or_insert(0) += 1;
    }
    counts
}

/// The sidebar row that holds a nested session: its nearest ancestor with a row. `None` when `id` has a row itself.
pub fn holding_row(id: Option<u64>, all: &[SessionSummary]) -> Option<u64> {
    // Most sessions have no parent and a row of their own: no maps for them on each frame that rebuilds the view.
    all.iter().find(|row| Some(row.id) == id)?.parent?;
    let ids = ids_of(all);
    let by_id: HashMap<u64, &SessionSummary> = all.iter().map(|row| (row.id, row)).collect();
    let mut seen = HashSet::new();
    let mut session = id.and_then(|id| by_id.get(&id).copied());
    while let Some(row) = session.filter(|row| nested(row, &ids)) {
        if !seen.insert(row.id) {
            return None;
        }
        session = by_id.get(&row.parent.unwrap_or(0)).copied();
    }
    if seen.is_empty() {
        None
    } else {
        session.map(|row| row.id)
    }
}

/// One folder of the sidebar, with the worktree folders shown under it.
#[derive(Debug, PartialEq)]
pub struct FolderRow {
    pub cwd: String,
    /// The newest `active_at` among them, so a folder rises when one of its worktrees was worked in.
    pub last_use: f64,
    /// In the order they are drawn.
    pub worktrees: Vec<FolderRow>,
}

/// The folders sessions work in, worked in last first. A folder that a session says it belongs under is nested there
/// when that folder has sessions of its own; otherwise it stays a root.
// shortcut: ties break by byte order of the path, where web uses `localeCompare`; they differ only for non-ASCII names.
pub fn folder_rows(sessions: &[&SessionSummary]) -> Vec<FolderRow> {
    let mut order: Vec<&str> = Vec::new();
    let mut own: HashMap<&str, f64> = HashMap::new();
    let mut claimed: HashMap<&str, &str> = HashMap::new();
    for session in sessions {
        let Some(cwd) = session.cwd.as_deref() else {
            continue;
        };
        if !own.contains_key(cwd) {
            order.push(cwd);
        }
        let newest = own.entry(cwd).or_insert(0.0);
        *newest = newest.max(session.active_at.unwrap_or(0.0));
        if let Some(under) = session.under.as_deref() {
            claimed.entry(cwd).or_insert(under);
        }
    }
    let parent_of = |cwd: &str| {
        claimed
            .get(cwd)
            .copied()
            .filter(|under| *under != cwd && own.contains_key(under))
    };
    // A folder that would end up under itself is a root, so no loop hides a folder from the sidebar.
    let loops = |cwd: &str| {
        let mut seen = HashSet::new();
        let mut at = parent_of(cwd);
        while let Some(here) = at.filter(|here| !seen.contains(here)) {
            if here == cwd {
                return true;
            }
            seen.insert(here);
            at = parent_of(here);
        }
        false
    };
    let mut children: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut roots = Vec::new();
    for &cwd in &order {
        match if loops(cwd) { None } else { parent_of(cwd) } {
            Some(parent) => children.entry(parent).or_default().push(cwd),
            None => roots.push(cwd),
        }
    }
    fn build(
        cwd: &str,
        own: &HashMap<&str, f64>,
        children: &HashMap<&str, Vec<&str>>,
    ) -> FolderRow {
        let mut worktrees: Vec<FolderRow> = children
            .get(cwd)
            .map(|list| list.iter().map(|each| build(each, own, children)).collect())
            .unwrap_or_default();
        let last_use = worktrees
            .iter()
            .map(|row| row.last_use)
            .fold(own.get(cwd).copied().unwrap_or(0.0), f64::max);
        worktrees.sort_by(by_last_use);
        FolderRow {
            cwd: cwd.to_owned(),
            last_use,
            worktrees,
        }
    }
    let mut rows: Vec<FolderRow> = roots
        .into_iter()
        .map(|cwd| build(cwd, &own, &children))
        .collect();
    rows.sort_by(by_last_use);
    rows
}

// The path breaks ties, so equal times do not swap rows.
fn by_last_use(left: &FolderRow, right: &FolderRow) -> std::cmp::Ordering {
    right
        .last_use
        .total_cmp(&left.last_use)
        .then_with(|| left.cwd.cmp(&right.cwd))
}

/// The row's own folder and every worktree's, depth first.
pub fn cwds_of(row: &FolderRow) -> Vec<&str> {
    std::iter::once(row.cwd.as_str())
        .chain(row.worktrees.iter().flat_map(cwds_of))
        .collect()
}

/// The folders in the order the sidebar draws them: the ones `order` does not name first, worked in last first, then
/// the named ones as saved. A name `order` lists twice, or that no session uses, is skipped.
pub fn ordered_folders(all: &[&SessionSummary], order: &[String]) -> Vec<FolderRow> {
    let rows = folder_rows(all);
    let named: HashSet<&str> = order.iter().map(String::as_str).collect();
    let (unnamed, mut named_rows): (Vec<FolderRow>, Vec<FolderRow>) = rows
        .into_iter()
        .partition(|row| !named.contains(row.cwd.as_str()));
    let mut out = unnamed;
    let mut placed = HashSet::new();
    for cwd in order {
        if !placed.insert(cwd.as_str()) {
            continue;
        }
        if let Some(at) = named_rows.iter().position(|row| row.cwd == *cwd) {
            out.push(named_rows.remove(at));
        }
    }
    out
}

/// Every folder and section in the order the sidebar keeps: `ordered_folders`, with the sections `sections` holds where
/// `order` puts them. A folder `order` does not name is above every section.
pub fn layout_order(
    all: &[&SessionSummary],
    order: &[String],
    sections: &BTreeMap<String, FolderSection>,
) -> Vec<String> {
    let folders: Vec<String> = ordered_folders(all, order)
        .into_iter()
        .map(|row| row.cwd)
        .collect();
    let known: HashSet<&str> = folders.iter().map(String::as_str).collect();
    let named: HashSet<&str> = order.iter().map(String::as_str).collect();
    let mut out: Vec<String> = folders
        .iter()
        .filter(|cwd| !named.contains(cwd.as_str()))
        .cloned()
        .collect();
    let mut placed = HashSet::new();
    for id in order {
        if !placed.insert(id.as_str()) {
            continue;
        }
        if known.contains(id.as_str()) || (is_section(id) && sections.contains_key(id)) {
            out.push(id.clone());
        }
    }
    out
}

/// The section each folder of `order` sits under: the nearest one above it, none above the first.
pub fn section_of(order: &[String]) -> HashMap<String, Option<String>> {
    let mut of = HashMap::new();
    let mut section: Option<&String> = None;
    for id in order {
        if is_section(id) {
            section = Some(id);
        } else {
            of.insert(id.clone(), section.cloned());
        }
    }
    of
}

/// `cwd` moved to the top of `section`, or above every section when `section` is not given.
pub fn move_to_section(order: &[String], cwd: &str, section: Option<&str>) -> Vec<String> {
    let mut rest: Vec<String> = order.iter().filter(|id| *id != cwd).cloned().collect();
    let at = section.map_or(0, |section| {
        rest.iter()
            .position(|id| id == section)
            .map_or(0, |at| at + 1)
    });
    rest.insert(at, cwd.to_owned());
    rest
}

/// `section` and its folders moved `by` sections up or down; the folders above every section stay.
pub fn move_section(order: &[String], section: &str, by: isize) -> Vec<String> {
    let mut blocks: Vec<Vec<String>> = vec![Vec::new()];
    for id in order {
        if is_section(id) {
            blocks.push(vec![id.clone()]);
        } else if let Some(last) = blocks.last_mut() {
            last.push(id.clone());
        }
    }
    let Some(at) = blocks
        .iter()
        .position(|block| block.first().map(String::as_str) == Some(section))
    else {
        return order.to_vec();
    };
    let to = at as isize + by;
    if at < 1 || to < 1 || to as usize >= blocks.len() {
        return order.to_vec();
    }
    let here = blocks.remove(at);
    blocks.insert(to as usize, here);
    blocks.concat()
}

/// One folder of the sidebar with the sessions it shows; a worktree's sessions sit in its folder's group.
#[derive(Debug)]
pub struct FolderGroup<'a> {
    pub cwd: String,
    pub sessions: Vec<&'a SessionSummary>,
}

/// `shown` (filtered, in the order to draw) split by `ordered_folders`. A folder with none of `shown` has no group.
/// Sessions with no folder go last, in the group named `LOOSE`.
pub fn group_by_folder<'a>(
    all: &[&SessionSummary],
    shown: &[&'a SessionSummary],
    order: &[String],
) -> Vec<FolderGroup<'a>> {
    let mut groups: Vec<FolderGroup<'a>> = ordered_folders(all, order)
        .iter()
        .map(|row| {
            let cwds: HashSet<&str> = cwds_of(row).into_iter().collect();
            FolderGroup {
                cwd: row.cwd.clone(),
                sessions: shown
                    .iter()
                    .copied()
                    .filter(|session| session.cwd.as_deref().is_some_and(|cwd| cwds.contains(cwd)))
                    .collect(),
            }
        })
        .collect();
    groups.push(FolderGroup {
        cwd: LOOSE.to_owned(),
        sessions: shown
            .iter()
            .copied()
            .filter(|session| session.cwd.is_none())
            .collect(),
    });
    groups.retain(|group| !group.sessions.is_empty());
    groups
}

/// How many of a folder's sessions are open: the count it was opened to, enough pages to reach the open session
/// (`current`), and all of them while searching, so no hit hides behind "more".
pub fn open_count(
    sessions: &[&SessionSummary],
    shown: usize,
    current: Option<u64>,
    searching: bool,
) -> usize {
    if searching {
        return sessions.len();
    }
    let at = sessions.iter().position(|row| Some(row.id) == current);
    shown.max(at.map_or(0, |at| (at + 1).div_ceil(FOLDER_PAGE) * FOLDER_PAGE))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(id: u64, cwd: &str, active_at: Option<f64>, under: Option<&str>) -> SessionSummary {
        serde_json::from_value(serde_json::json!({
            "id": id, "title": format!("Session {id}"), "cwd": cwd, "busy": false, "archived": false,
            "activeAt": active_at, "unseen": false, "under": under,
        }))
        .unwrap()
    }

    fn plain(id: u64, cwd: &str) -> SessionSummary {
        session(id, cwd, None, None)
    }

    fn refs(rows: &[SessionSummary]) -> Vec<&SessionSummary> {
        rows.iter().collect()
    }

    const REPO: &str = "/work/repo";
    const SIDE: &str = "/data/worktrees/repo/side";

    fn roots(rows: &[SessionSummary]) -> Vec<(String, Vec<String>)> {
        folder_rows(&refs(rows))
            .into_iter()
            .map(|row| {
                (
                    row.cwd,
                    row.worktrees.into_iter().map(|tree| tree.cwd).collect(),
                )
            })
            .collect()
    }

    #[test]
    fn a_worktree_shows_under_its_folder_when_that_folder_has_sessions_and_stays_a_root_when_not() {
        let rows = [plain(1, REPO), session(2, SIDE, None, Some(REPO))];
        assert_eq!(roots(&rows), [(REPO.into(), vec![SIDE.to_owned()])]);
        let lone = [session(1, SIDE, None, Some(REPO))];
        assert_eq!(roots(&lone), [(SIDE.into(), vec![])]);
    }

    #[test]
    fn roots_sort_by_the_newest_run_among_them_and_worktrees_by_their_own() {
        let rows = [
            session(1, REPO, Some(10.0), None),
            session(2, SIDE, Some(50.0), Some(REPO)),
            session(3, "/data/worktrees/repo/old", Some(20.0), Some(REPO)),
            session(4, "/work/other", Some(30.0), None),
        ];
        let found = folder_rows(&refs(&rows));
        assert_eq!(
            found.iter().map(|row| row.cwd.as_str()).collect::<Vec<_>>(),
            [REPO, "/work/other"]
        );
        assert_eq!(found[0].last_use, 50.0);
        assert_eq!(
            found[0]
                .worktrees
                .iter()
                .map(|row| row.cwd.as_str())
                .collect::<Vec<_>>(),
            [SIDE, "/data/worktrees/repo/old"]
        );
        assert_eq!(cwds_of(&found[0]), [REPO, SIDE, "/data/worktrees/repo/old"]);
    }

    #[test]
    fn equal_times_break_by_path_sessions_without_a_folder_are_skipped_and_a_loop_keeps_both() {
        let mut none = plain(3, "/c");
        none.cwd = None;
        let rows = [plain(1, "/b"), plain(2, "/a"), none];
        assert_eq!(
            roots(&rows)
                .into_iter()
                .map(|row| row.0)
                .collect::<Vec<_>>(),
            ["/a", "/b"]
        );
        let looped = [
            session(1, "/a", None, Some("/b")),
            session(2, "/b", None, Some("/a")),
        ];
        assert_eq!(
            roots(&looped)
                .into_iter()
                .map(|row| row.0)
                .collect::<Vec<_>>(),
            ["/a", "/b"]
        );
    }

    fn names(groups: &[FolderGroup<'_>]) -> Vec<String> {
        groups.iter().map(|group| group.cwd.clone()).collect()
    }

    fn order(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| (*id).to_owned()).collect()
    }

    fn three() -> Vec<SessionSummary> {
        vec![
            session(1, "/work/a", Some(10.0), None),
            session(2, "/work/b", Some(30.0), None),
            session(3, "/work/c", Some(20.0), None),
        ]
    }

    #[test]
    fn folders_a_saved_order_does_not_name_come_first_and_a_name_nobody_uses_or_listed_twice_is_skipped()
     {
        let all = three();
        let all = refs(&all);
        assert_eq!(
            names(&group_by_folder(&all, &all, &order(&["/work/a"]))),
            ["/work/b", "/work/c", "/work/a"]
        );
        assert_eq!(
            names(&group_by_folder(
                &all,
                &all,
                &order(&["/work/c", "/work/a", "/work/b"])
            )),
            ["/work/c", "/work/a", "/work/b"]
        );
        assert_eq!(
            names(&group_by_folder(
                &all,
                &all,
                &order(&["/gone", "/work/b", "/work/b"])
            )),
            ["/work/c", "/work/a", "/work/b"]
        );
    }

    #[test]
    fn a_folder_with_none_of_the_shown_sessions_has_no_group_and_loose_sessions_go_last() {
        let all = three();
        let all = refs(&all);
        let only = [all[1]];
        assert_eq!(names(&group_by_folder(&all, &only, &[])), ["/work/b"]);

        let mut loose = plain(1, REPO);
        loose.cwd = None;
        let rows = [loose, plain(2, REPO)];
        let rows = refs(&rows);
        assert_eq!(names(&group_by_folder(&rows, &rows, &[])), [REPO, LOOSE]);
    }

    #[test]
    fn a_worktrees_sessions_sit_in_its_folders_group() {
        let rows = [plain(1, REPO), session(2, SIDE, None, Some(REPO))];
        let rows = refs(&rows);
        let groups = group_by_folder(&rows, &rows, &[]);
        assert_eq!(groups.len(), 1);
        assert_eq!(
            groups[0]
                .sessions
                .iter()
                .map(|row| row.id)
                .collect::<Vec<_>>(),
            [1, 2]
        );
    }

    #[test]
    fn a_folder_opens_what_was_asked_every_page_up_to_the_open_session_and_all_while_searching() {
        let many: Vec<SessionSummary> = (1..=12).map(|id| plain(id, REPO)).collect();
        let many = refs(&many);
        assert_eq!(open_count(&many, 5, None, false), 5);
        assert_eq!(open_count(&many, 5, Some(7), false), 10);
        assert_eq!(open_count(&many, 10, Some(3), false), 10);
        assert_eq!(open_count(&many, 5, None, true), 12);
    }

    const WORK: &str = "section:work";
    const LATER: &str = "section:later";

    #[test]
    fn unnamed_folders_come_first_and_sections_and_folders_that_no_longer_exist_are_dropped() {
        let all = vec![
            session(1, "/a", Some(10.0), None),
            session(2, "/b", Some(20.0), None),
            session(3, "/new", Some(5.0), None),
        ];
        let sections: BTreeMap<String, FolderSection> = [WORK, LATER]
            .into_iter()
            .map(|id| (id.to_owned(), FolderSection { name: id.into() }))
            .collect();
        assert_eq!(
            layout_order(
                &refs(&all),
                &order(&[WORK, "/b", "/gone", "section:gone", LATER, "/a"]),
                &sections
            ),
            ["/new", WORK, "/b", LATER, "/a"]
        );
    }

    #[test]
    fn each_folder_gets_the_nearest_section_above_it() {
        let of = section_of(&order(&["/top", WORK, "/b", "/c", LATER, "/d"]));
        assert_eq!(of["/top"], None);
        assert_eq!(of["/b"].as_deref(), Some(WORK));
        assert_eq!(of["/c"].as_deref(), Some(WORK));
        assert_eq!(of["/d"].as_deref(), Some(LATER));
    }

    #[test]
    fn a_folder_moves_to_the_top_of_a_section_or_above_every_section() {
        let list = order(&["/top", WORK, "/b", LATER, "/d"]);
        assert_eq!(
            move_to_section(&list, "/top", Some(LATER)),
            order(&[WORK, "/b", LATER, "/top", "/d"])
        );
        assert_eq!(
            move_to_section(&list, "/d", None),
            order(&["/d", "/top", WORK, "/b", LATER])
        );
    }

    #[test]
    fn a_section_moves_with_its_folders_past_one_or_several_never_above_the_unsectioned() {
        let list = order(&["/top", WORK, "/b", "/c", LATER, "/d"]);
        let swapped = order(&["/top", LATER, "/d", WORK, "/b", "/c"]);
        assert_eq!(move_section(&list, LATER, -1), swapped);
        assert_eq!(move_section(&list, WORK, 1), swapped);
        assert_eq!(move_section(&list, WORK, -1), list);
        assert_eq!(move_section(&list, LATER, 1), list);

        let three = order(&[WORK, "/b", LATER, "/d", "section:third", "/e"]);
        assert_eq!(
            move_section(&three, WORK, 2),
            order(&[LATER, "/d", "section:third", "/e", WORK, "/b"])
        );
        assert_eq!(
            move_section(&three, "section:third", -2),
            order(&["section:third", "/e", WORK, "/b", LATER, "/d"])
        );
        assert_eq!(move_section(&three, WORK, 3), three);
    }

    fn nested(id: u64, parent: Option<u64>, busy: bool) -> SessionSummary {
        let mut row = plain(id, "/work");
        row.parent = parent;
        row.busy = busy;
        row
    }

    #[test]
    fn a_session_started_from_one_in_the_list_is_nested_at_every_level_and_one_from_a_gone_parent_is_not()
     {
        let ids = |rows: Vec<&SessionSummary>| rows.iter().map(|row| row.id).collect::<Vec<_>>();
        let all = [
            nested(1, None, false),
            nested(2, Some(1), false),
            nested(3, Some(2), false),
            nested(4, None, false),
        ];
        assert_eq!(ids(sidebar_sessions(&all)), [1, 4]);
        let orphan = [nested(2, Some(1), false), nested(3, None, false)];
        assert_eq!(ids(sidebar_sessions(&orphan)), [2, 3]);
        // A child of an archived parent is hidden because the list it is checked against is the full one.
        let mut archived = nested(1, None, false);
        archived.archived = true;
        let both = [archived, nested(2, Some(1), false)];
        assert_eq!(ids(sidebar_sessions(&both)), [1]);
    }

    #[test]
    fn the_row_that_holds_an_open_child_is_its_nearest_ancestor_with_a_row_and_a_loop_ends() {
        let all = [
            nested(1, None, false),
            nested(2, Some(1), false),
            nested(3, Some(2), false),
            nested(4, None, false),
        ];
        assert_eq!(holding_row(Some(2), &all), Some(1));
        assert_eq!(holding_row(Some(3), &all), Some(1));
        assert_eq!(holding_row(Some(1), &all), None);
        assert_eq!(holding_row(Some(4), &all), None);
        assert_eq!(holding_row(None, &all), None);
        assert_eq!(holding_row(Some(5), &[nested(5, Some(9), false)]), None);
        assert_eq!(
            holding_row(
                Some(1),
                &[nested(1, Some(2), false), nested(2, Some(1), false)]
            ),
            None
        );
    }

    #[test]
    fn working_counts_counts_only_the_working_ones_started_from_this_session() {
        let all = [
            nested(1, None, false),
            nested(2, Some(1), true),
            nested(3, Some(1), true),
            nested(4, Some(1), false),
            nested(5, Some(9), true),
            nested(6, None, true),
        ];
        let counts = working_counts(&all);
        assert_eq!(counts.get(&1), Some(&2));
        assert_eq!(counts.get(&9), Some(&1));
        assert_eq!(counts.get(&6), None);
    }

    #[test]
    fn the_latest_activity_is_first_never_worked_in_is_last_and_equal_times_keep_their_order() {
        let mut rows = [
            session(1, "/a", None, None),
            session(2, "/a", Some(100.0), None),
            session(3, "/a", Some(100.0), None),
            session(4, "/a", Some(300.0), None),
        ];
        rows.sort_by(newest_first);
        assert_eq!(
            rows.iter().map(|row| row.id).collect::<Vec<_>>(),
            [4, 2, 3, 1]
        );
    }

    #[test]
    fn a_layout_reads_what_the_server_stores_and_writes_it_back_without_empty_looks() {
        let stored = r##"{"order":["section:s","/a"],"collapsed":["/a"],
            "folders":{"/a":{"name":"Alpha","color":"teal"},"/b":{}},
            "sections":{"section:s":{"name":"Work"}}}"##;
        let layout: FolderLayout = serde_json::from_str(stored).unwrap();
        assert_eq!(layout.folders["/a"].color, Some(FolderColor::Teal));
        let written = serde_json::to_value(&layout).unwrap();
        assert_eq!(
            written["folders"]["/a"],
            serde_json::json!({"name":"Alpha","color":"teal"})
        );
        assert_eq!(written["folders"]["/b"], serde_json::json!({}));
        assert_eq!(
            serde_json::from_str::<FolderLayout>("{}").unwrap(),
            FolderLayout::default()
        );
    }
}
