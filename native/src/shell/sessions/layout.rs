//! The sidebar's folder order, sections, folds, names and colours, kept on the server (web's `use-folder-layout.ts`).
//! A state machine: `Waiting` until the stored layout has come, `Held` after, and an edit made before it would save
//! over everything the server keeps, so it is refused. Edits apply at once and are written in the order made by a
//! `Saver`.

use crate::folders::{FolderLayout, FolderLook, FolderSection};
use crate::saver::Context;
use crate::stream::background;
use crate::{State, api};

#[derive(Default)]
pub enum Layout {
    #[default]
    Waiting,
    Held(FolderLayout),
}

impl Layout {
    pub fn shown(&self) -> &FolderLayout {
        static EMPTY: FolderLayout = FolderLayout {
            order: Vec::new(),
            collapsed: Vec::new(),
            folders: std::collections::BTreeMap::new(),
            sections: std::collections::BTreeMap::new(),
        };
        match self {
            Self::Held(layout) => layout,
            Self::Waiting => &EMPTY,
        }
    }
}

/// Asks the server for the stored layout, now, whenever the list stream reconnects and whenever the window comes back
/// to the front, so a change made on the phone shows on the computer and a first read that failed is made up. A
/// failed read leaves what is shown as it was. An answer is dropped when an edit was made since the read started, or
/// a write is still on its way: what it holds is older than what is shown.
pub fn read(s: &State) {
    let started = s.sessions.edits;
    background(
        s,
        |servers| api::folder_layout(&servers.current()),
        move |s, _, answer| {
            if s.sessions.edits != started || s.sessions.layout_saver.pending() {
                return false;
            }
            match answer {
                Ok(layout) if s.sessions.layout.shown() != &layout => {
                    s.sessions.layout = Layout::Held(layout);
                    true
                }
                Ok(layout) => {
                    s.sessions.layout = Layout::Held(layout);
                    false
                }
                Err(_) => false,
            }
        },
    );
}

/// Applies `make` to the layout and writes the result; nothing happens before the stored layout is here.
pub fn change(s: &mut State, make: impl FnOnce(&FolderLayout) -> FolderLayout) {
    let Layout::Held(held) = &s.sessions.layout else {
        return;
    };
    let next = make(held);
    s.sessions.layout = Layout::Held(next.clone());
    s.sessions.edits += 1;
    let context = Context::of(s);
    s.sessions.layout_saver.send(context, next);
}

pub fn set_order(s: &mut State, order: Vec<String>) {
    change(s, |layout| FolderLayout {
        order,
        ..layout.clone()
    });
}

pub fn toggle_fold(s: &mut State, id: &str) {
    change(s, |layout| {
        let mut next = layout.clone();
        if let Some(at) = next.collapsed.iter().position(|each| each == id) {
            next.collapsed.remove(at);
        } else {
            next.collapsed.push(id.to_owned());
        }
        next
    });
}

/// A field given as `None` is cleared; a folder left with neither keeps no entry.
pub fn set_look(s: &mut State, cwd: &str, patch: FolderLookPatch) {
    change(s, |layout| {
        let mut next = layout.clone();
        let mut look = next.folders.get(cwd).cloned().unwrap_or_default();
        if let Some(name) = patch.name {
            look.name = name;
        }
        if let Some(color) = patch.color {
            look.color = color;
        }
        if look == FolderLook::default() {
            next.folders.remove(cwd);
        } else {
            next.folders.insert(cwd.to_owned(), look);
        }
        next
    });
}

/// What to change in a folder's look: a field left out stays, one that is `Some(None)` goes.
#[derive(Default)]
pub struct FolderLookPatch {
    pub name: Option<Option<String>>,
    pub color: Option<Option<crate::folders::FolderColor>>,
}

/// Creates the section when it is new; `order` is the whole order with it in place.
pub fn set_section(s: &mut State, id: &str, name: &str, order: Option<Vec<String>>) {
    change(s, |layout| {
        let mut next = layout.clone();
        if let Some(order) = order {
            next.order = order;
        }
        next.sections.insert(
            id.to_owned(),
            FolderSection {
                name: name.to_owned(),
            },
        );
        next
    });
}

/// Only the heading goes: its folders join the section above it.
pub fn remove_section(s: &mut State, id: &str) {
    change(s, |layout| {
        let mut next = layout.clone();
        next.sections.remove(id);
        next.order.retain(|each| each != id);
        next.collapsed.retain(|each| each != id);
        next
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composer::notice::Tone;
    use crate::prefs::Prefs;
    use crate::{folders::FolderColor, stub};

    fn held() -> State {
        let mut s = State::with(Prefs::memory());
        s.sessions.layout = Layout::Held(FolderLayout::default());
        s
    }

    fn layout(s: &State) -> &FolderLayout {
        s.sessions.layout.shown()
    }

    #[test]
    fn an_edit_before_the_stored_layout_has_come_changes_nothing_so_it_cannot_save_over_it() {
        let mut s = State::with(Prefs::memory());
        toggle_fold(&mut s, "/a");
        set_order(&mut s, vec!["/a".into()]);
        assert!(matches!(s.sessions.layout, Layout::Waiting));
        assert!(!s.sessions.layout_saver.pending(), "nothing was sent");
    }

    #[test]
    fn folds_toggle_looks_merge_and_a_look_with_nothing_left_is_dropped() {
        let mut s = held();
        toggle_fold(&mut s, "/a");
        toggle_fold(&mut s, "/b");
        toggle_fold(&mut s, "/a");
        assert_eq!(layout(&s).collapsed, ["/b"]);

        set_look(
            &mut s,
            "/a",
            FolderLookPatch {
                name: Some(Some("Alpha".into())),
                ..Default::default()
            },
        );
        set_look(
            &mut s,
            "/a",
            FolderLookPatch {
                color: Some(Some(FolderColor::Red)),
                ..Default::default()
            },
        );
        assert_eq!(layout(&s).folders["/a"].name.as_deref(), Some("Alpha"));
        assert_eq!(layout(&s).folders["/a"].color, Some(FolderColor::Red));
        set_look(
            &mut s,
            "/a",
            FolderLookPatch {
                name: Some(None),
                ..Default::default()
            },
        );
        set_look(
            &mut s,
            "/a",
            FolderLookPatch {
                color: Some(None),
                ..Default::default()
            },
        );
        assert!(!layout(&s).folders.contains_key("/a"));
    }

    #[test]
    fn a_section_is_created_with_its_order_and_removing_it_leaves_its_folders_where_they_are() {
        let mut s = held();
        let order: Vec<String> = ["/a", "section:x", "/b"].map(str::to_owned).to_vec();
        set_section(&mut s, "section:x", "Work", Some(order.clone()));
        assert_eq!(layout(&s).order, order);
        assert_eq!(layout(&s).sections["section:x"].name, "Work");
        toggle_fold(&mut s, "section:x");
        remove_section(&mut s, "section:x");
        assert_eq!(layout(&s).order, ["/a", "/b"]);
        assert!(layout(&s).sections.is_empty() && layout(&s).collapsed.is_empty());
    }

    #[test]
    fn edits_are_written_in_order_and_a_pile_of_them_is_one_write_of_the_last() {
        let (url, requests) = stub::answering(200, "{}");
        let mut s = held();
        s.servers = crate::api::Servers::new(&url, None);
        for step in 1..=3 {
            set_order(&mut s, vec![format!("/{step}")]);
        }
        // The last layout is always written; those before it may be folded into it.
        let mut last = None;
        while let Some(request) = std::iter::from_fn(|| {
            requests
                .recv_timeout(std::time::Duration::from_millis(1500))
                .ok()
        })
        .find(|request| request.line.starts_with("PUT /api/folder-layout"))
        {
            last = Some(request.json());
            if last
                .as_ref()
                .is_some_and(|body| body["order"] == serde_json::json!(["/3"]))
            {
                break;
            }
        }
        assert_eq!(last.unwrap()["order"], serde_json::json!(["/3"]));
    }

    #[test]
    fn a_failed_write_says_so() {
        let mut s = held();
        s.servers = crate::api::Servers::new("http://127.0.0.1:9", None);
        toggle_fold(&mut s, "/a");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while s.notice.is_none() && std::time::Instant::now() < deadline {
            crate::stream::answers(&mut s, &mut rune::Tx::default());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(
            s.notice.as_ref().map(|notice| notice.said()),
            Some((Tone::Error, "Could not save the folder layout."))
        );
    }

    #[test]
    fn the_stored_layout_replaces_what_is_shown_and_opens_the_way_to_edits() {
        let (url, _) = stub::routed(&[(
            "GET /api/folder-layout",
            200,
            r#"{"order":["/z"],"collapsed":[],"folders":{},"sections":{}}"#,
        )]);
        let mut s = State::with(Prefs::memory());
        s.servers = crate::api::Servers::new(&url, None);
        read(&s);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while matches!(s.sessions.layout, Layout::Waiting) && std::time::Instant::now() < deadline {
            crate::stream::answers(&mut s, &mut rune::Tx::default());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(layout(&s).order, ["/z"]);
        toggle_fold(&mut s, "/a");
        assert_eq!(layout(&s).collapsed, ["/a"]);
    }

    fn wait_for(s: &mut State, done: impl Fn(&State) -> bool) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !done(s) && std::time::Instant::now() < deadline {
            crate::stream::answers(s, &mut rune::Tx::default());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    /// Takes answers for `ms` milliseconds: what is dropped must stay dropped, so there is no condition to wait for.
    fn pump(s: &mut State, ms: u64) {
        let until = std::time::Instant::now() + std::time::Duration::from_millis(ms);
        while std::time::Instant::now() < until {
            crate::stream::answers(s, &mut rune::Tx::default());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    #[test]
    fn a_read_that_started_before_an_edit_is_dropped_and_one_that_started_after_is_kept() {
        let stale = r#"{"order":["/stale"],"collapsed":[],"folders":{},"sections":{}}"#;
        let (url, _) = stub::routed(&[("GET /api/folder-layout", 200, stale), ("PUT", 200, "{}")]);
        let mut s = held();
        s.servers = crate::api::Servers::new(&url, None);
        read(&s);
        // The edit lands before the answer is taken: the answer is older than what is shown.
        toggle_fold(&mut s, "/a");
        pump(&mut s, 500);
        assert_eq!(
            layout(&s).order,
            Vec::<String>::new(),
            "the stale read changed nothing"
        );
        assert_eq!(layout(&s).collapsed, ["/a"]);

        // With the write done and no edit since, a read is what the server has.
        s.sessions
            .layout_saver
            .close(std::time::Duration::from_secs(10));
        s.sessions.layout_saver = crate::saver::Saver::new(api::save_folder_layout, "x");
        read(&s);
        wait_for(&mut s, |s| layout(s).order == ["/stale"]);
        assert_eq!(layout(&s).order, ["/stale"]);
    }

    #[test]
    fn a_read_is_dropped_while_a_write_is_still_on_its_way() {
        let stale = r#"{"order":["/stale"],"collapsed":[],"folders":{},"sections":{}}"#;
        let (url, _) = stub::routed(&[("GET /api/folder-layout", 200, stale)]);
        let mut s = held();
        s.servers = crate::api::Servers::new(&url, None);
        // A write sent and not yet done.
        s.sessions.layout_saver = crate::saver::Saver::new(
            |_, _| {
                std::thread::sleep(std::time::Duration::from_millis(800));
                Ok(())
            },
            "x",
        );
        let context = Context::of(&s);
        s.sessions
            .layout_saver
            .send(context, FolderLayout::default());
        read(&s);
        pump(&mut s, 400);
        assert!(layout(&s).order.is_empty(), "the stale read was dropped");
        s.sessions
            .layout_saver
            .close(std::time::Duration::from_secs(5));
    }

    #[test]
    fn the_list_stream_coming_back_reads_the_layout_again() {
        let stored = r#"{"order":["/z"],"collapsed":[],"folders":{},"sections":{}}"#;
        let (url, requests) = stub::routed(&[("GET /api/folder-layout", 200, stored)]);
        let mut s = State::with(Prefs::memory());
        s.servers = crate::api::Servers::new(&url, None);
        // The first read failed, so the layout is still waiting; the stream's first frame makes it up.
        assert!(matches!(s.sessions.layout, Layout::Waiting));
        let list = r#"{"type":"sessions","sessions":[]}"#;
        s.outbox
            .send(crate::stream::Frame::List(Ok(
                serde_json::from_str(list).unwrap()
            )))
            .unwrap();
        crate::stream::answers(&mut s, &mut rune::Tx::default());
        assert_eq!(
            stub::next(&requests).line,
            "GET /api/folder-layout HTTP/1.1"
        );
        wait_for(&mut s, |s| layout(s).order == ["/z"]);
        assert_eq!(layout(&s).order, ["/z"]);
    }
}
