//! What the session list draws, from the rows, the saved layout and the filter: web's `sessions.tsx` before its JSX.
//! Pure, so the grouping, the paging, the folds and the search ranking are tested without a window.

use std::collections::HashMap;

use crate::folders::{
    FOLDER_PAGE, FolderColor, FolderLayout, LOOSE, cwds_of, group_by_folder, holding_row,
    is_section, layout_order, newest_first, open_count, ordered_folders, section_of,
    sidebar_sessions, working_counts,
};
use crate::format::folder_name;
use crate::fuzzy::fuzzy_match;
use crate::protocol::SessionSummary;

/// What narrows the list: the archive switch, the search box, how many each folder opened, and the open session.
pub struct Filter<'a> {
    pub archived: bool,
    pub query: &'a str,
    /// How many each folder was opened to; one missing from it shows a page.
    pub counts: &'a HashMap<String, usize>,
    pub current: Option<u64>,
    /// The sessions the extensions' filters keep, sorted; `None` keeps them all.
    pub kept: Option<&'a [u64]>,
}

/// One row of a folder: the session, the characters of its title the search matched, and how many sessions started
/// from it work.
pub struct Row<'a> {
    pub session: &'a SessionSummary,
    pub ranges: Vec<(usize, usize)>,
    pub working: usize,
}

pub struct Group<'a> {
    pub cwd: String,
    /// What the header says: the name set by hand, else the folder's own.
    pub name: String,
    /// The characters of `name` the search matched.
    pub ranges: Vec<(usize, usize)>,
    pub color: Option<FolderColor>,
    pub rows: Vec<Row<'a>>,
    pub section: Option<String>,
    pub folded: bool,
    /// How many rows are open (`open_count`).
    pub open: usize,
    pub can_move_up: bool,
    pub can_move_down: bool,
    /// The folders just above and below it among those drawn, which a move swaps it with.
    pub above: Option<String>,
    pub below: Option<String>,
}

impl Group<'_> {
    /// A working session, else one unseen: the mark a folded folder shows.
    pub fn marked(&self) -> Option<&SessionSummary> {
        marked(self.rows.iter().map(|row| row.session))
    }
}

pub struct Section<'a> {
    pub id: String,
    pub name: String,
    pub folders: usize,
    pub folded: bool,
    pub marked: Option<&'a SessionSummary>,
    pub can_move_up: bool,
    pub can_move_down: bool,
}

pub struct Block<'a> {
    /// `None` for the folders above every section.
    pub section: Option<Section<'a>>,
    pub groups: Vec<Group<'a>>,
}

pub struct Listing<'a> {
    pub blocks: Vec<Block<'a>>,
    /// What stands in the list's place when it has no row.
    pub empty: Option<&'static str>,
    /// Every section, top down, as a folder's menu offers them.
    pub sections: Vec<(String, String)>,
    /// Every folder and section the layout keeps, not only those drawn: what an edit of the order starts from.
    pub full_order: Vec<String>,
}

fn marked<'a>(
    sessions: impl Iterator<Item = &'a SessionSummary> + Clone,
) -> Option<&'a SessionSummary> {
    sessions
        .clone()
        .find(|session| session.busy)
        .or_else(|| sessions.into_iter().find(|session| session.unseen))
}

/// A session the search found: where, and how well.
struct Hit<'a> {
    session: &'a SessionSummary,
    score: f64,
    title: Vec<(usize, usize)>,
    folder: Vec<(usize, usize)>,
}

pub fn listing<'a>(
    rows: &'a [SessionSummary],
    layout: &FolderLayout,
    filter: &Filter<'_>,
) -> Listing<'a> {
    let top = sidebar_sessions(rows);
    let working = working_counts(rows);
    let focus = holding_row(filter.current, rows).or(filter.current);
    // The name its folder's header shows, so a search finds the sessions of a folded folder by the folder.
    let header_of: HashMap<String, String> = ordered_folders(&top, &layout.order)
        .iter()
        .flat_map(|row| {
            let name = layout
                .folders
                .get(&row.cwd)
                .and_then(|look| look.name.clone())
                .unwrap_or_else(|| folder_name(Some(&row.cwd)).to_owned());
            cwds_of(row)
                .into_iter()
                .map(|cwd| (cwd.to_owned(), name.clone()))
                .collect::<Vec<_>>()
        })
        .collect();
    let mut by_age = top.clone();
    by_age.sort_by(|left, right| newest_first(left, right));
    let mut hits: Vec<Hit<'a>> = by_age
        .into_iter()
        .filter(|session| session.archived == filter.archived)
        .filter(|session| {
            filter
                .kept
                .is_none_or(|kept| kept.binary_search(&session.id).is_ok())
        })
        .filter_map(|session| {
            let title = session.title.as_deref().unwrap_or("New session");
            let folder = session
                .cwd
                .as_deref()
                .and_then(|cwd| header_of.get(cwd))
                .map_or("", String::as_str);
            // Title first, so its offsets stay as they are; the folder's hits are shifted onto its header.
            let found = fuzzy_match(&format!("{title} {folder}"), filter.query)?;
            let offset = title.chars().count() + 1;
            Some(Hit {
                session,
                score: found.score,
                title: found
                    .ranges
                    .iter()
                    .copied()
                    .filter(|&(start, _)| start < offset - 1)
                    .collect(),
                folder: found
                    .ranges
                    .iter()
                    .filter(|&&(start, _)| start >= offset)
                    .map(|&(start, end)| (start - offset, end - offset))
                    .collect(),
            })
        })
        .collect();
    // Without a query every score is equal, so the newest stays first either way.
    hits.sort_by(|left, right| {
        right
            .score
            .total_cmp(&left.score)
            .then_with(|| newest_first(left.session, right.session))
    });
    let shown: Vec<&SessionSummary> = hits.iter().map(|hit| hit.session).collect();
    let by_id: HashMap<u64, &Hit<'a>> = hits.iter().map(|hit| (hit.session.id, hit)).collect();

    let filtering = !filter.query.trim().is_empty();
    let full_order = layout_order(&top, &layout.order, &layout.sections);
    let under = section_of(&full_order);
    let sections: Vec<(String, String)> = full_order
        .iter()
        .filter(|id| is_section(id))
        .map(|id| {
            let name = layout
                .sections
                .get(id)
                .map_or_else(|| "Section".to_owned(), |section| section.name.clone());
            (id.clone(), name)
        })
        .collect();
    let folds = |id: &str| !filtering && layout.collapsed.iter().any(|each| each == id);
    let all: Vec<Group<'a>> = group_by_folder(&top, &shown, &layout.order)
        .into_iter()
        .map(|group| {
            let look = layout.folders.get(&group.cwd);
            let hits_of_first = group
                .sessions
                .first()
                .and_then(|session| by_id.get(&session.id))
                .map(|hit| hit.folder.clone())
                .unwrap_or_default();
            let wanted = filter
                .counts
                .get(&group.cwd)
                .copied()
                .unwrap_or(FOLDER_PAGE);
            Group {
                name: look
                    .and_then(|look| look.name.clone())
                    .unwrap_or_else(|| folder_name(Some(&group.cwd)).to_owned()),
                ranges: hits_of_first,
                color: look.and_then(|look| look.color),
                section: under.get(&group.cwd).cloned().flatten(),
                folded: folds(&group.cwd),
                open: open_count(&group.sessions, wanted, focus, filtering),
                rows: group
                    .sessions
                    .iter()
                    .map(|&session| Row {
                        session,
                        ranges: by_id
                            .get(&session.id)
                            .map(|hit| hit.title.clone())
                            .unwrap_or_default(),
                        working: working.get(&session.id).copied().unwrap_or(0),
                    })
                    .collect(),
                cwd: group.cwd,
                can_move_up: false,
                can_move_down: false,
                above: None,
                below: None,
            }
        })
        .collect();
    // Drawn top down: the folders above every section, `no folder` last of them, then each section's own.
    let mut rest = all;
    let (mut drawn, mut others): (Vec<_>, Vec<_>) =
        rest.drain(..).partition(|group| group.section.is_none());
    for (id, _) in &sections {
        let (mine, other): (Vec<_>, Vec<_>) = others
            .drain(..)
            .partition(|group| group.section.as_ref() == Some(id));
        drawn.extend(mine);
        others = other;
    }
    // What a section says about its folders counts those a fold hides.
    let stats: HashMap<&str, (usize, Option<&'a SessionSummary>)> = sections
        .iter()
        .map(|(id, _)| {
            let own: Vec<&Group<'a>> = drawn
                .iter()
                .filter(|group| group.section.as_ref() == Some(id))
                .collect();
            let sessions = own
                .iter()
                .flat_map(|group| group.rows.iter().map(|row| row.session));
            (id.as_str(), (own.len(), marked(sessions)))
        })
        .collect();
    // A folded section still shows the folder of the open session, so the open row never goes out of reach.
    let mut groups: Vec<Group<'a>> = drawn
        .into_iter()
        .filter(|group| {
            group.section.as_deref().is_none_or(|section| {
                !folds(section) || group.rows.iter().any(|row| Some(row.session.id) == focus)
            })
        })
        .collect();
    let count = groups.len();
    for index in 0..count {
        groups[index].can_move_up = index > 0 && groups[index - 1].cwd != LOOSE;
        groups[index].can_move_down = index + 1 < count && groups[index + 1].cwd != LOOSE;
        groups[index].above = groups[index]
            .can_move_up
            .then(|| groups[index - 1].cwd.clone());
        groups[index].below = groups[index]
            .can_move_down
            .then(|| groups[index + 1].cwd.clone());
    }
    // A filter keeps only the sections it found something in; without one, an empty section is where to move to.
    let narrowed = filtering || filter.archived || filter.kept.is_some();
    let (unsectioned, mut others): (Vec<_>, Vec<_>) =
        groups.drain(..).partition(|group| group.section.is_none());
    let mut blocks = vec![Block {
        section: None,
        groups: unsectioned,
    }];
    let section_count = sections.len();
    for (index, (id, name)) in sections.iter().enumerate() {
        let (mine, other): (Vec<_>, Vec<_>) = others
            .drain(..)
            .partition(|group| group.section.as_ref() == Some(id));
        others = other;
        let (folders, marked) = stats[id.as_str()];
        if narrowed && folders == 0 {
            continue;
        }
        blocks.push(Block {
            section: Some(Section {
                id: id.clone(),
                name: name.clone(),
                folders,
                folded: folds(id),
                marked,
                can_move_up: index > 0,
                can_move_down: index + 1 < section_count,
            }),
            groups: mine,
        });
    }
    let empty = if shown.is_empty() {
        Some(if filter.archived {
            "No archived sessions"
        } else if !filtering {
            "No sessions"
        } else {
            "No sessions match"
        })
    } else {
        None
    };
    Listing {
        blocks,
        empty,
        sections,
        full_order,
    }
}

/// The rows in the order they are drawn, so stepping follows the filters, the folds and the pages opened.
pub fn visible(listing: &Listing<'_>) -> Vec<u64> {
    listing
        .blocks
        .iter()
        .flat_map(|block| &block.groups)
        .filter(|group| !group.folded)
        .flat_map(|group| group.rows.iter().take(group.open))
        .map(|row| row.session.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folders::{FolderLook, FolderSection};

    fn row(id: u64, title: &str, cwd: &str, active: f64) -> SessionSummary {
        serde_json::from_value(serde_json::json!({
            "id": id, "title": title, "cwd": cwd, "busy": false, "archived": false, "activeAt": active, "unseen": false,
        }))
        .unwrap()
    }

    fn filter<'a>(query: &'a str, counts: &'a HashMap<String, usize>) -> Filter<'a> {
        Filter {
            archived: false,
            query,
            counts,
            current: None,
            kept: None,
        }
    }

    fn sample() -> Vec<SessionSummary> {
        vec![
            row(1, "Fix the login", "/work/web", 10.0),
            row(2, "Add search to the sidebar", "/work/web", 40.0),
            row(3, "Deploy script", "/work/ops", 30.0),
            row(4, "Notes", "/home/me/notes", 20.0),
        ]
    }

    fn folders<'a>(listing: &'a Listing<'a>) -> Vec<(&'a str, Vec<u64>)> {
        listing
            .blocks
            .iter()
            .flat_map(|block| &block.groups)
            .map(|group| {
                (
                    group.cwd.as_str(),
                    group.rows.iter().map(|row| row.session.id).collect(),
                )
            })
            .collect()
    }

    #[test]
    fn folders_come_worked_in_last_first_each_with_its_sessions_newest_first() {
        let rows = sample();
        let counts = HashMap::new();
        let list = listing(&rows, &FolderLayout::default(), &filter("", &counts));
        assert_eq!(
            folders(&list),
            [
                ("/work/web", vec![2, 1]),
                ("/work/ops", vec![3]),
                ("/home/me/notes", vec![4])
            ]
        );
        assert_eq!(list.empty, None);
        assert_eq!(list.blocks[0].groups[0].name, "web");
    }

    #[test]
    fn a_name_and_a_colour_from_the_layout_replace_the_folders_own() {
        let rows = sample();
        let mut layout = FolderLayout::default();
        layout.folders.insert(
            "/work/web".into(),
            FolderLook {
                name: Some("Website".into()),
                color: Some(FolderColor::Teal),
            },
        );
        let counts = HashMap::new();
        let list = listing(&rows, &layout, &filter("", &counts));
        let group = &list.blocks[0].groups[0];
        assert_eq!(
            (group.name.as_str(), group.color),
            ("Website", Some(FolderColor::Teal))
        );
    }

    #[test]
    fn a_folder_opens_five_sessions_then_more_in_steps_and_all_of_them_while_searching() {
        let rows: Vec<SessionSummary> = (1..=12)
            .map(|id| row(id, &format!("Task {id}"), "/w", id as f64))
            .collect();
        let mut counts = HashMap::new();
        let list = listing(&rows, &FolderLayout::default(), &filter("", &counts));
        assert_eq!(list.blocks[0].groups[0].open, 5);
        assert_eq!(visible(&list).len(), 5);
        counts.insert("/w".to_owned(), 10);
        let list = listing(&rows, &FolderLayout::default(), &filter("", &counts));
        assert_eq!(list.blocks[0].groups[0].open, 10);
        let list = listing(&rows, &FolderLayout::default(), &filter("task", &counts));
        assert_eq!(list.blocks[0].groups[0].open, 12);

        // The open session's page is open too, whatever the count says.
        counts.clear();
        let list = listing(
            &rows,
            &FolderLayout::default(),
            &Filter {
                current: Some(1),
                ..filter("", &counts)
            },
        );
        assert_eq!(
            list.blocks[0].groups[0].open, 15,
            "three pages, to reach the oldest"
        );
    }

    #[test]
    fn the_search_ranks_by_score_then_age_and_highlights_the_title_and_the_folders_header() {
        let rows = sample();
        let counts = HashMap::new();
        let list = listing(&rows, &FolderLayout::default(), &filter("sidebar", &counts));
        assert_eq!(folders(&list), [("/work/web", vec![2])]);
        // "Add search to the sidebar": `sidebar` is characters 18 to 25.
        assert_eq!(list.blocks[0].groups[0].rows[0].ranges, [(18, 25)]);

        // A word of the folder's name finds the folder's sessions, and the header shows the hit.
        let list = listing(&rows, &FolderLayout::default(), &filter("ops", &counts));
        assert_eq!(folders(&list), [("/work/ops", vec![3])]);
        let group = &list.blocks[0].groups[0];
        assert_eq!(group.ranges, [(0, 3)]);
        assert!(
            group.rows[0].ranges.is_empty(),
            "the title has no hit of its own: `ops` is only in the folder"
        );

        let list = listing(&rows, &FolderLayout::default(), &filter("zzz", &counts));
        assert_eq!(list.empty, Some("No sessions match"));
        assert!(list.blocks.iter().all(|block| block.groups.is_empty()));

        // Better matches first: a word start beats the middle of a word.
        let two = vec![
            row(1, "prefix the thing", "/a", 50.0),
            row(2, "fix the thing", "/a", 10.0),
        ];
        let list = listing(&two, &FolderLayout::default(), &filter("fix", &counts));
        assert_eq!(folders(&list), [("/a", vec![2, 1])]);
    }

    #[test]
    fn the_archive_switch_shows_only_archived_sessions_and_says_so_when_there_are_none() {
        let mut rows = sample();
        rows[2].archived = true;
        let counts = HashMap::new();
        let archived = Filter {
            archived: true,
            ..filter("", &counts)
        };
        let list = listing(&rows, &FolderLayout::default(), &archived);
        assert_eq!(folders(&list), [("/work/ops", vec![3])]);
        let none = [row(1, "a", "/a", 1.0)];
        assert_eq!(
            listing(&none, &FolderLayout::default(), &archived).empty,
            Some("No archived sessions")
        );
        assert_eq!(
            listing(&[], &FolderLayout::default(), &filter("", &counts)).empty,
            Some("No sessions")
        );
    }

    fn sectioned() -> FolderLayout {
        let mut layout = FolderLayout {
            order: [
                "section:work",
                "/work/web",
                "/work/ops",
                "section:later",
                "/home/me/notes",
            ]
            .map(str::to_owned)
            .to_vec(),
            ..FolderLayout::default()
        };
        layout.sections.insert(
            "section:work".into(),
            FolderSection {
                name: "Work".into(),
            },
        );
        layout.sections.insert(
            "section:later".into(),
            FolderSection {
                name: "Later".into(),
            },
        );
        layout
    }

    #[test]
    fn sections_hold_the_folders_after_them_and_fold_with_the_open_session_kept_in_reach() {
        let rows = sample();
        let counts = HashMap::new();
        let list = listing(&rows, &sectioned(), &filter("", &counts));
        let names: Vec<(Option<&str>, Vec<&str>)> = list
            .blocks
            .iter()
            .map(|block| {
                (
                    block.section.as_ref().map(|section| section.name.as_str()),
                    block
                        .groups
                        .iter()
                        .map(|group| group.cwd.as_str())
                        .collect(),
                )
            })
            .collect();
        assert_eq!(
            names,
            [
                (None, vec![]),
                (Some("Work"), vec!["/work/web", "/work/ops"]),
                (Some("Later"), vec!["/home/me/notes"])
            ]
        );
        assert_eq!(list.blocks[1].section.as_ref().unwrap().folders, 2);

        let mut layout = sectioned();
        layout.collapsed.push("section:work".into());
        let list = listing(&rows, &layout, &filter("", &counts));
        let work = &list.blocks[1];
        assert!(
            work.groups.is_empty(),
            "folded: its folders are out of sight"
        );
        assert_eq!(
            work.section.as_ref().unwrap().folders,
            2,
            "but still its own"
        );
        // With one of its sessions open, its folder stays.
        let open = Filter {
            current: Some(3),
            ..filter("", &counts)
        };
        let list = listing(&rows, &layout, &open);
        assert_eq!(
            list.blocks[1]
                .groups
                .iter()
                .map(|group| group.cwd.as_str())
                .collect::<Vec<_>>(),
            ["/work/ops"]
        );
        // A search unfolds, so no hit hides.
        let list = listing(&rows, &layout, &filter("deploy", &counts));
        assert_eq!(list.blocks[1].groups.len(), 1);
    }

    #[test]
    fn an_extension_filter_keeps_its_sessions_and_only_the_sections_they_are_in() {
        let rows = sample();
        let counts = HashMap::new();
        let kept = Filter {
            kept: Some(&[3, 4]),
            ..filter("", &counts)
        };
        let list = listing(&rows, &sectioned(), &kept);
        assert_eq!(
            folders(&list),
            [("/work/ops", vec![3]), ("/home/me/notes", vec![4])]
        );
        let none = Filter {
            kept: Some(&[]),
            ..filter("", &counts)
        };
        let list = listing(&rows, &sectioned(), &none);
        assert!(folders(&list).is_empty());
        assert_eq!(list.empty, Some("No sessions"));
        assert_eq!(list.blocks.len(), 1, "no empty section stays");
    }

    #[test]
    fn a_search_keeps_only_the_sections_it_found_something_in() {
        let rows = sample();
        let counts = HashMap::new();
        let list = listing(&rows, &sectioned(), &filter("notes", &counts));
        let sections: Vec<&str> = list
            .blocks
            .iter()
            .filter_map(|block| block.section.as_ref().map(|section| section.name.as_str()))
            .collect();
        assert_eq!(sections, ["Later"]);
        // Without a filter an empty section stays, where a folder can be moved to.
        let mut lonely = sectioned();
        lonely.order.push("section:empty".into());
        lonely.sections.insert(
            "section:empty".into(),
            FolderSection {
                name: "Empty".into(),
            },
        );
        let list = listing(&rows, &lonely, &filter("", &counts));
        assert_eq!(list.blocks.len(), 4);
        assert_eq!(list.blocks[3].section.as_ref().unwrap().folders, 0);
    }

    #[test]
    fn only_the_neighbours_a_folder_may_swap_with_are_offered_and_nothing_moves_past_no_folder() {
        let mut rows = sample();
        rows.push(SessionSummary {
            cwd: None,
            ..row(9, "Loose", "", 5.0)
        });
        let counts = HashMap::new();
        let list = listing(&rows, &FolderLayout::default(), &filter("", &counts));
        let moves: Vec<(&str, bool, bool)> = list
            .blocks
            .iter()
            .flat_map(|block| &block.groups)
            .map(|group| (group.cwd.as_str(), group.can_move_up, group.can_move_down))
            .collect();
        assert_eq!(
            moves,
            [
                ("/work/web", false, true),
                ("/work/ops", true, true),
                ("/home/me/notes", true, false),
                // Its own menu is never drawn, so these two say nothing.
                (LOOSE, true, false)
            ]
        );
    }

    #[test]
    fn a_folded_folder_or_section_shows_the_mark_of_what_works_or_waits_in_it() {
        let mut rows = sample();
        rows[0].unseen = true;
        rows[1].busy = true;
        let counts = HashMap::new();
        let list = listing(&rows, &FolderLayout::default(), &filter("", &counts));
        assert_eq!(list.blocks[0].groups[0].marked().map(|row| row.id), Some(2));
        rows[1].busy = false;
        let list = listing(&rows, &FolderLayout::default(), &filter("", &counts));
        assert_eq!(list.blocks[0].groups[0].marked().map(|row| row.id), Some(1));
    }

    #[test]
    fn a_session_started_from_another_has_no_row_and_its_working_shows_on_its_parent() {
        let mut rows = sample();
        let mut child = row(7, "Subagent", "/work/web", 50.0);
        child.parent = Some(2);
        child.busy = true;
        rows.push(child);
        let counts = HashMap::new();
        let list = listing(&rows, &FolderLayout::default(), &filter("", &counts));
        assert_eq!(folders(&list)[0], ("/work/web", vec![2, 1]));
        assert_eq!(list.blocks[0].groups[0].rows[0].working, 1);
        // Open, it is held by its parent's row, whose page is open.
        let open = Filter {
            current: Some(7),
            ..filter("", &counts)
        };
        let list = listing(&rows, &FolderLayout::default(), &open);
        assert!(list.blocks[0].groups[0].open >= 1);
    }
}
