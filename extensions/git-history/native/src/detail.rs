//! One commit, or the uncommitted changes (web's `commit-detail.tsx`, `changes-view.tsx`, `preview.tsx`,
//! `file-tree.tsx` and `reword-form.tsx`): the message, Reword, a summary, and the diffs with the changed files
//! beside them on a wide page. The diff is `rune-kit`'s `DiffView`, the files its `Tree`.

use std::cmp::Ordering;
use std::collections::HashSet;

use pi_durable_agent_native_sdk::diff::{counts, look};
use pi_durable_agent_native_sdk::rune::tok::TextStyle;
use pi_durable_agent_native_sdk::rune::{El, ScrollSpec, col, el, icon, row, text, text_input};
use pi_durable_agent_native_sdk::rune_kit::diff::{DiffMode, DiffView, parse};
use pi_durable_agent_native_sdk::rune_kit::{ButtonVariant, FileTree, SplitView, Tree, TreeItem};
use pi_durable_agent_native_sdk::serde_json::json;
use pi_durable_agent_native_sdk::theme::{Theme, text as type_, text::LEADING_DIFF, text::medium};
use pi_durable_agent_native_sdk::{PageCx, alert, format, icon_button, text_button};

use super::page::page_button;
use super::*;

/// The detail's title, which takes the keyboard when it opens: the page's keys bubble from it.
pub(crate) const TITLE: &str = "git-history-title";
const DIFF: &str = "git-history-diff";
/// The scroller `DiffView` keys inside its root when it draws its scroll bar.
const SCROLLER: &str = "git-history-diff/scroll-scroll-area/scroll";
/// An arrow press scrolls the diff a couple of lines, as a scroll box does.
const SCROLL_STEP: f32 = 40.0;
/// Web's `md`: narrower, the diff is read alone.
const TREE_FROM: f32 = 768.0;
/// Narrower than this, two columns are each too narrow to read: the diff keeps one.
const SPLIT_FROM: f32 = 560.0;
const TREE_WIDTH: f32 = 240.0;
const TREE_MIN: f32 = 160.0;
const TREE_MAX: f32 = 464.0;
const TREE_PREF: &str = "extension.git-history.tree-width";

/// The server's `changes` before its patch is read.
#[derive(Deserialize)]
struct Raw {
    files: Vec<ChangedFile>,
    patch: String,
    truncated: bool,
}

/// The order the file tree shows: folders before files, dot names first, then names without case.
fn tree_order(left: &str, right: &str) -> Ordering {
    let (a, b): (Vec<&str>, Vec<&str>) = (left.split('/').collect(), right.split('/').collect());
    for i in 0..a.len().min(b.len()) {
        let (x_dir, y_dir) = (i < a.len() - 1, i < b.len() - 1);
        if x_dir != y_dir {
            return if x_dir {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }
        let x_dot = a[i].starts_with('.');
        if x_dot != b[i].starts_with('.') {
            return if x_dot {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }
        let order = a[i].to_lowercase().cmp(&b[i].to_lowercase());
        if order != Ordering::Equal {
            return order;
        }
    }
    a.len().cmp(&b.len())
}

/// The tree's path for each file: Git can replace a file with a folder in one diff, and a tree cannot hold both
/// at one path, so the file becomes `a (file)`.
fn tree_paths(paths: &[&str]) -> Vec<String> {
    let mut taken: HashSet<String> = paths.iter().map(|path| (*path).to_owned()).collect();
    paths
        .iter()
        .map(|path| {
            let mut name = (*path).to_owned();
            while paths
                .iter()
                .any(|other| other.starts_with(&format!("{name}/")))
                || (name != *path && taken.contains(&name))
            {
                name.push_str(" (file)");
            }
            taken.insert(name.clone());
            name
        })
        .collect()
}

fn saved_tree_width<S: Host>(s: &S) -> f32 {
    s.pref(TREE_PREF)
        .and_then(|width| width.parse::<f32>().ok())
        .unwrap_or(TREE_WIDTH)
        .clamp(TREE_MIN, TREE_MAX)
}

/// The mode the diff shows in, `room` points wide: split only as Appearance asks and with room for two sides.
fn mode_for<S: Host>(s: &S, room: f32) -> DiffMode {
    if s.pref("diff_layout").as_deref() == Some("split") && room >= SPLIT_FROM {
        DiffMode::Split
    } else {
        DiffMode::Unified
    }
}

/// The diff's room: the page less the changed-files column when it shows.
fn diff_room(held: &GitHistory) -> f32 {
    let tree = match &held.diff {
        Some((_, Diff::Ready { .. }))
            if held.size[0] >= TREE_FROM && held.lines.files().len() > 1 =>
        {
            held.pane.as_ref().map_or(TREE_WIDTH, |pane| pane.width())
        }
        _ => 0.0,
    };
    held.size[0] - tree
}

fn follow_room<S: Host>(s: &mut S) {
    let room = diff_room(held_mut(s));
    let mode = mode_for(s, room);
    let lines = &mut held_mut(s).lines;
    if lines.mode() != mode {
        lines.set_mode(mode);
    }
}

pub(crate) fn resized<S: Host>(s: &mut S, size: [f32; 2]) {
    held_mut(s).size = size;
    follow_room(s);
}

/// Reads `target`'s changes; the working tree is read each time it opens, a commit comes from the server's cache.
pub(crate) fn read<S: Host>(s: &mut S, target: String) {
    let Some(id) = s.session() else {
        return;
    };
    let (actions, width) = (s.actions(), saved_tree_width(s));
    let held = held_mut(s);
    held.reword = None;
    held.diff = Some((target.clone(), Diff::Reading));
    held.lines = DiffState::default();
    held.tree = TreeModel::default();
    held.scroll.set(0.0);
    held.pane
        .get_or_insert_with(|| PaneState::new(width).range(TREE_MIN, TREE_MAX));
    held.diffs.request(actions, move |actions| {
        let asked = if target == WORKING {
            "worktree"
        } else {
            &target
        };
        let answer = call::<Raw>(&actions, "changes", id, &json!({ "target": asked })).map(|raw| {
            // The diff follows the tree's order, not Git's plain path order; a binary file has no lines to show.
            let mut diffs = parse(&raw.patch);
            diffs.retain(|file| !file.binary);
            diffs.sort_by(|a, b| tree_order(a.path(), b.path()));
            Changes {
                files: raw.files,
                truncated: raw.truncated,
                diffs,
            }
        });
        (id, target, answer)
    });
}

pub(crate) fn poll<S: Host>(s: &mut S, tx: &mut Tx) -> bool {
    let session = s.session();
    let held = held_mut(s);
    let mut changed = false;
    if let Some((from, target, answer)) = held.diffs.take()
        && Some(from) == session
        && held.diff.as_ref().is_some_and(|(open, _)| *open == target)
    {
        let shown = match answer {
            Err(error) => Diff::Failed(error),
            Ok(changes) => {
                let carried: HashSet<&str> = changes.diffs.iter().map(|file| file.path()).collect();
                let outside = changes
                    .files
                    .iter()
                    .filter(|file| !carried.contains(file.path.as_str()))
                    .cloned()
                    .collect();
                let paths: Vec<&str> = changes.diffs.iter().map(|file| file.path()).collect();
                let data = changes
                    .diffs
                    .iter()
                    .enumerate()
                    .map(|(at, file)| (at, file.additions() as u32, file.deletions() as u32));
                let mut tree = FileTree::new()
                    .key("git-history-files")
                    .build(tree_paths(&paths).into_iter().zip(data));
                tree.expand_all();
                held.tree = tree;
                held.lines = DiffState::new(changes.diffs);
                Diff::Ready {
                    files: changes.files,
                    truncated: changes.truncated,
                    outside,
                }
            }
        };
        held.diff = Some((target, shown));
        follow_room(s);
        changed = true;
    }
    let held = held_mut(s);
    if let Some((from, answer)) = held.rewords.take()
        && Some(from) == session
    {
        match answer {
            // The rewrite moves this commit and the ones after it: the list is read again, the page goes back to it.
            Ok(()) => {
                held.reword = None;
                held.place = Place::List;
                held.diff = None;
                if let Some(viewed) = held.viewed.clone() {
                    page::focus_row(tx, &viewed);
                }
                page::read(s);
            }
            Err(error) => {
                if let Some(form) = &mut held.reword {
                    form.saving = false;
                    form.error = Some(error);
                }
            }
        }
        changed = true;
    }
    changed
}

/// An arrow over the diff: a couple of lines, as a wheel would, the scroller clamping at either end.
pub(crate) fn scroll<S: Host>(s: &mut S, tx: &mut Tx, by: isize) {
    let at = held_mut(s).scroll.get();
    tx.scroll_to_y(SCROLLER, (at + by as f32 * SCROLL_STEP).max(0.0));
}

/// A file picked in the tree: unfolded, and its header scrolled to the top.
fn pick<S: Host>(s: &mut S, id: &str, tx: &mut Tx) {
    let held = held_mut(s);
    let Some((at, ..)) = held.tree.get(id).and_then(|node| node.data) else {
        return;
    };
    held.lines.set_collapsed(at, false);
    held.lines.scroll_to_file(at, tx);
}

fn back<S: Host>(s: &mut S, tx: &mut Tx) {
    let held = held_mut(s);
    held.place = Place::List;
    held.reword = None;
    if let Some(viewed) = held.viewed.clone() {
        page::focus_row(tx, &viewed);
    }
}

fn start_reword<S: Host>(s: &mut S, tx: &mut Tx) {
    let held = held_mut(s);
    if held.reword.is_some() {
        held.reword = None;
        return;
    }
    let Some(commit) = open_commit(held) else {
        return;
    };
    held.reword = Some(Reword {
        subject: TextEdit::new(&commit.subject),
        body: TextEdit::new(&commit.body),
        saving: false,
        error: None,
    });
    tx.focus_when_shown("git-history-reword-title", false);
}

fn save_reword<S: Host>(s: &mut S, _: &mut Tx) {
    let Some(id) = s.session() else {
        return;
    };
    let actions = s.actions();
    let held = held_mut(s);
    let Some(hash) = open_commit(held).map(|commit| commit.hash.clone()) else {
        return;
    };
    let Some(form) = &mut held.reword else {
        return;
    };
    if form.saving || form.subject.text.trim().is_empty() {
        return;
    }
    form.saving = true;
    form.error = None;
    let args = json!({ "hash": hash, "subject": form.subject.text, "body": form.body.text });
    held.rewords.request(actions, move |actions| {
        (id, call::<Value>(&actions, "reword", id, &args).map(|_| ()))
    });
}

/// The open commit as the loaded list has it; `None` for the working tree, or a commit the list no longer holds.
fn open_commit(held: &GitHistory) -> Option<&Commit> {
    let Place::Commit(target) = &held.place else {
        return None;
    };
    held.history
        .as_ref()?
        .commits
        .iter()
        .find(|commit| &commit.hash == target)
}

pub(crate) fn view<S: Host>(s: &S, cx: &PageCx, _: &mut Vec<El>) -> El {
    let Some(held) = held(s) else {
        return el();
    };
    let t = s.theme();
    let commit = open_commit(held);
    let target = match &held.place {
        Place::Commit(target) => target.as_str(),
        _ => "",
    };
    let header = header::<S>(s, t, held, commit, target);
    let lines = match held.diff.as_ref().map(|(_, diff)| diff) {
        Some(Diff::Ready { .. }) if !held.lines.files().is_empty() => {
            Some(diff::<S>(s, t, held, cx))
        }
        _ => None,
    };
    let top = col()
        .key("git-history-detail-top")
        .w_full()
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(header);
    // The message stays readable over a long diff and gives way to it on a short page; the Reword form takes more.
    let share = if held.reword.is_some() { 0.8 } else { 0.45 };
    let top = match lines {
        Some(_) => top.max_h((held.size[1] * share).max(120.0)),
        None => top.grow(1.0),
    };
    col()
        .key("git-history-detail")
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .child(top)
        .children(lines)
}

fn header<S: Host>(
    s: &S,
    t: &Theme,
    held: &GitHistory,
    commit: Option<&Commit>,
    target: &str,
) -> El {
    let title_text = match commit {
        Some(commit) if commit.subject.is_empty() => "(no message)".to_owned(),
        Some(commit) => commit.subject.clone(),
        None if target == WORKING => "Uncommitted changes".to_owned(),
        None => target.chars().take(12).collect(),
    };
    let title = text(title_text)
        .key(TITLE)
        .role("heading")
        .wrap()
        .font(medium(type_::INTERFACE))
        .color(t.ink)
        .focusable(true)
        .keyboard_focus_only()
        // Web's `outline-none`: the title holds the keyboard for the page's keys, it is no control.
        .no_focus_ring();
    let meta = match commit {
        Some(commit) => row()
            .gap(8.0)
            .child(text(commit.short.clone()).font(type_::CODE).color(t.faint))
            .child(text(commit.author.clone()).font(type_::CODE).color(t.faint))
            .child(
                text(format::ago(commit.at, s.now()))
                    .font(type_::CODE)
                    .color(t.faint)
                    .help(format::moment(commit.at)),
            ),
        None => row().child(
            text(if target == WORKING {
                "the working tree"
            } else {
                target
            })
            .font(type_::CODE)
            .color(t.faint),
        ),
    };
    // Only a commit the upstream cannot reach: not incoming, and unpushed or on a branch with no upstream.
    let upstream = held
        .history
        .as_ref()
        .and_then(|history| history.upstream.as_ref());
    let rewordable =
        commit.is_some_and(|commit| !commit.remote && (upstream.is_none() || commit.unpushed));
    let reword_button = rewordable.then(|| {
        text_button::plain("Reword", ButtonVariant::Outline)
            .leading(icon(&PENCIL, 14.0))
            .build(t.kit())
            .key("git-history-reword")
            .on_press(start_reword::<S>)
    });
    let back = icon_button::view(
        t,
        "git-history-back",
        "Back to the history",
        &ARROW_LEFT,
        icon_button::ICON_SM,
        None,
    )
    .on_press(back::<S>);
    col()
        .w_full()
        .px(12.0)
        .py(12.0)
        .gap(12.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(back)
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .gap(6.0)
                        .child(title)
                        .children(
                            commit
                                .filter(|commit| !commit.body.is_empty())
                                .map(|commit| {
                                    text(commit.body.clone())
                                        .wrap()
                                        .selectable(true)
                                        .font(type_::INTERFACE)
                                        .color(t.muted)
                                }),
                        )
                        .child(meta),
                )
                .children(reword_button),
        )
        .children(
            commit
                .zip(held.reword.as_ref())
                .map(|(commit, form)| reword_form::<S>(t, commit, form)),
        )
        .children(summary(t, held))
}

/// The file count and line counts, the size note, and the files that have no diff to show.
fn summary(t: &Theme, held: &GitHistory) -> Vec<El> {
    let Some((_, diff)) = &held.diff else {
        return Vec::new();
    };
    let (files, truncated, outside) = match diff {
        Diff::Reading => {
            return vec![
                text("Reading changes…")
                    .font(type_::INTERFACE)
                    .color(t.muted),
            ];
        }
        Diff::Failed(error) => return vec![alert::view(t, error)],
        Diff::Ready {
            files,
            truncated,
            outside,
        } => (files, *truncated, outside),
    };
    let added: u64 = files.iter().map(|file| file.added).sum();
    let deleted: u64 = files.iter().map(|file| file.deleted).sum();
    let mut parts = vec![
        row()
            .gap(12.0)
            .center_y()
            .child(
                text(format!(
                    "{} {}",
                    files.len(),
                    if files.len() == 1 { "file" } else { "files" }
                ))
                .font(type_::META)
                .color(t.muted),
            )
            .child(counts(t, added as usize, deleted as usize)),
    ];
    if truncated {
        parts.push(alert::warn(
            t,
            "Preview stops at 400 KiB and 500 new files: files that fit keep their diff, the rest are listed without one.",
        ));
    }
    if files.is_empty() {
        parts.push(text("No changes.").font(type_::META).color(t.muted));
    }
    if !outside.is_empty() {
        parts.push(col().w_full().children(outside.iter().map(|file| {
            row()
                .key(format!("git-history-outside/{}", file.path))
                .w_full()
                .py(6.0)
                .gap(8.0)
                .center_y()
                .border_sides([1.0, 0.0, 0.0, 0.0], t.edge_soft)
                .child(
                    text(file.path.clone())
                        .font(type_::CODE)
                        .color(t.ink)
                        .truncate()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0),
                )
                .child(if file.binary {
                    text("binary").font(type_::META).color(t.muted)
                } else {
                    counts(t, file.added as usize, file.deleted as usize)
                })
                .child(text("no text diff").font(type_::META).color(t.muted))
        })));
    }
    parts
}

fn reword_form<S: Host>(t: &Theme, commit: &Commit, form: &Reword) -> El {
    let field = |edit: &TextEdit, key: &str, label: &str| {
        text_input(edit, type_::INTERFACE)
            .key(key.to_owned())
            .label(label.to_owned())
            .color(t.ink)
            .w_full()
            .px(10.0)
            .py(6.0)
            .fill(t.sunken)
            .border(
                1.0,
                if form.error.is_some() {
                    t.danger
                } else {
                    t.edge_soft
                },
            )
            .on_submit(save_reword::<S>)
    };
    let caption = |words: &str| text(words.to_owned()).font(type_::META).color(t.muted);
    let able = !form.saving && !form.subject.text.trim().is_empty();
    col()
        .w_full()
        .gap(8.0)
        .padding(12.0)
        .fill(t.panel)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.edge_soft)
        .child(
            text(format!(
                "{} and the commits after it get new ids. The files stay as they are.",
                commit.short
            ))
            .wrap()
            .font(type_::META)
            .color(t.muted),
        )
        .child(caption("Title"))
        .child(
            field(&form.subject, "git-history-reword-title", "Title")
                .single_line()
                .on_edit(|s: &mut S| &mut reword_mut(s).subject),
        )
        .child(caption("Description"))
        .child(
            field(&form.body, "git-history-reword-body", "Description")
                .min_h(6.0 * type_::INTERFACE.line_height + 12.0)
                .on_edit(|s: &mut S| &mut reword_mut(s).body),
        )
        .children(form.error.as_deref().map(|error| {
            text(error.to_owned())
                .role("alert")
                .wrap()
                .font(type_::META)
                .color(t.danger)
        }))
        .child(
            row()
                .gap(8.0)
                .child(
                    page_button(t, "Cancel")
                        .key("git-history-reword-cancel")
                        .opacity(if form.saving { 0.4 } else { 1.0 })
                        .on_press(|s: &mut S| {
                            if !reword_mut(s).saving {
                                held_mut(s).reword = None;
                            }
                        }),
                )
                .child(
                    text_button::primary(t, if form.saving { "Saving…" } else { "Save" })
                        .disabled(!able)
                        .build(t.kit())
                        .key("git-history-reword-save")
                        .on_press(save_reword::<S>),
                ),
        )
}

/// The open form; a handler only runs while it is drawn, so one is there.
fn reword_mut<S: Host>(s: &mut S) -> &mut Reword {
    held_mut(s).reword.get_or_insert_with(|| Reword {
        subject: TextEdit::default(),
        body: TextEdit::default(),
        saving: false,
        error: None,
    })
}

/// The diffs, with the changed files beside them on a wide page with more than one file.
fn diff<S: Host>(s: &S, t: &Theme, held: &GitHistory, cx: &PageCx) -> El {
    let scroll = Rc::clone(&held.scroll);
    let lines = DiffView::new(
        |s: &S| &held_or_panic(s).lines,
        |s: &mut S| &mut held_mut(s).lines,
    )
    .key(DIFF)
    .look(look(t))
    .syntax_theme(t.syntax())
    .code_font(TextStyle {
        line_height: LEADING_DIFF,
        ..type_::CODE
    })
    .sticky_headers(true)
    .scroll_bar(true)
    .touch_select_code(cx.touch)
    .on_scroll_offset(move |at| scroll.set(at.offset[1]))
    .build(s, t.kit())
    .grow(1.0)
    .min_h(0.0)
    .border_sides([1.0, 0.0, 0.0, 0.0], t.edge_soft);
    let (Some(pane), true) = (
        held.pane.as_ref(),
        held.size[0] >= TREE_FROM && held.lines.files().len() > 1,
    ) else {
        return lines;
    };
    let tree = Tree::new(
        |s: &S| &held_or_panic(s).tree,
        |s: &mut S| &mut held_mut(s).tree,
        |node: &FileNode<(usize, u32, u32)>| node.label(),
    )
    .name("Changed files")
    .row(|node, row| match node.data {
        Some((_, added, removed)) => TreeItem::file(node, row).changes(added, removed),
        None => TreeItem::file(node, row),
    })
    .on_select(pick::<S>)
    .build(s, t.kit());
    col().w_full().grow(1.0).min_h(0.0).child(
        SplitView::new(lines)
            .key("git-history-split")
            .titlebar(false)
            .hide_sidebar_toggle()
            .flat_main(true)
            .no_background()
            .grip_tab_stop(true)
            .grip_labels("Resize file tree", "")
            .region_labels("Changed files", "")
            .on_sidebar_width_change(|s: &mut S, width: f32| {
                s.set_pref(TREE_PREF, width.round().to_string());
                follow_room(s);
            })
            .sidebar(
                pane,
                |s: &mut S| {
                    held_mut(s)
                        .pane
                        .get_or_insert_with(|| PaneState::new(TREE_WIDTH))
                },
                // Straight in: a column around the tree collapses its viewport.
                tree.fill(t.panel),
            )
            .build(t.kit()),
    )
}

/// The page's state, which a view drawn from it always finds.
fn held_or_panic<S: Host>(s: &S) -> &GitHistory {
    held(s).expect("the git history page is drawn from its own state")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_come_before_files_dot_names_first_then_names_without_case() {
        let mut paths = vec!["b.rs", "A/z.rs", ".github/ci.yml", "a.rs", ".env", "B/a.rs"];
        paths.sort_by(|a, b| tree_order(a, b));
        assert_eq!(
            paths,
            [".github/ci.yml", "A/z.rs", "B/a.rs", ".env", "a.rs", "b.rs"]
        );
    }

    #[test]
    fn a_file_replaced_by_a_folder_keeps_its_own_row() {
        assert_eq!(
            tree_paths(&["a", "a/b.rs", "c.rs"]),
            ["a (file)", "a/b.rs", "c.rs"]
        );
        // A name already taken by a real file goes one step further.
        assert_eq!(
            tree_paths(&["a", "a/b.rs", "a (file)"]),
            ["a (file) (file)", "a/b.rs", "a (file)"]
        );
    }
}
