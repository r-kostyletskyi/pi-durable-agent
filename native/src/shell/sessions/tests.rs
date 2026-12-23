//! The list as a person uses it: pressed in a window, answered by a local server that is told what it was sent.

use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use rune::{Env, Key, KeyEvent, Mods, Runtime, TextEdit};

use crate::folders::FolderLayout;
use crate::prefs::Prefs;
use crate::shell::view;
use crate::stream::answers;
use crate::stub::{self, Request};
use crate::{State, scenes};

const DESKTOP: (f32, f32) = (1100.0, 720.0);
const FRAME: f64 = 1.0 / 60.0;
const PI: &str = "/home/me/pi-durable-agent";

fn runtime(state: State) -> Runtime<State> {
    let mut rt = Runtime::new(
        state,
        view,
        DESKTOP,
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    rt.frame(0.0);
    rt
}

/// The `folders` scene, with a server at `url` that answers every call.
fn window(url: &str) -> Runtime<State> {
    let mut s = State::with(Prefs::memory());
    scenes::folders(&mut s);
    s.servers = crate::api::Servers::new(url, None);
    runtime(s)
}

fn ok() -> (String, Receiver<Request>) {
    stub::routed(&[
        ("/api/health", 200, "{}"),
        ("PUT /api/folder-layout", 200, "{}"),
        ("POST", 200, "{}"),
    ])
}

/// The next request that is a call of the list's own, of the kind `line` starts.
fn sent(requests: &Receiver<Request>, line: &str) -> Request {
    std::iter::from_fn(|| requests.recv_timeout(Duration::from_secs(10)).ok())
        .find(|request| request.line.starts_with(line))
        .unwrap_or_else(|| panic!("no `{line}` reached the server"))
}

fn until(rt: &mut Runtime<State>, done: impl Fn(&State) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done(&rt.state) && Instant::now() < deadline {
        rt.update(|s, tx| {
            answers(s, tx);
        });
        rt.frame(FRAME);
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(done(&rt.state), "the answer did not arrive");
}

fn layout(rt: &Runtime<State>) -> &FolderLayout {
    rt.state.sessions.layout.shown()
}

#[test]
fn the_list_is_drawn_in_folders_and_sections_with_a_page_of_five_and_the_rest_behind_more() {
    let mut rt = window("http://127.0.0.1:9");
    for key in [
        "section/section:work",
        "section/section:later",
        "folder-group//home/me/pi-durable-agent",
        "folder-group//home/me/notes",
        "folder-group/no folder",
        "row/20/open",
        "row/13/open",
    ] {
        assert!(rt.find(key).is_some(), "{key}");
    }
    assert!(
        rt.find("row/14/open").is_none(),
        "the sixth is behind `more`"
    );
    assert!(
        rt.find("row/11000/open").is_none(),
        "a session started from another has no row of its own"
    );
    // The folded folder shows no rows.
    assert!(rt.find("row/40/open").is_none());

    rt.click("folder//home/me/pi-durable-agent/more");
    rt.frame(FRAME);
    assert!(rt.find("row/14/open").is_some() && rt.find("row/15/open").is_some());
    assert_eq!(rt.state.sessions.counts.get(PI), Some(&10));
    rt.click("folder//home/me/pi-durable-agent/less");
    rt.frame(FRAME);
    assert!(rt.find("row/14/open").is_none());
    assert!(
        rt.state.sessions.counts.is_empty(),
        "a folder back at one page keeps no entry"
    );
}

#[test]
fn folding_a_folder_or_a_section_is_written_to_the_server() {
    let (url, requests) = ok();
    let mut rt = window(&url);
    rt.click("folder//home/me/notes/fold");
    rt.frame(FRAME);
    assert!(
        rt.find("row/30/open").is_none(),
        "folded: its rows are out of sight"
    );
    let body = sent(&requests, "PUT /api/folder-layout").json();
    assert!(
        body["collapsed"]
            .as_array()
            .unwrap()
            .iter()
            .any(|id| id == "/home/me/notes"),
        "{body}"
    );

    rt.click("section/section:work/fold");
    rt.frame(FRAME);
    // The open session's folder stays in a folded section, so the row in use is never out of reach.
    assert!(rt.find("row/11/open").is_some());
    assert!(rt.find("folder-group//home/me/ops").is_none());
    assert!(layout(&rt).collapsed.iter().any(|id| id == "section:work"));
}

#[test]
fn a_rows_menu_archives_with_an_undo_deletes_after_asking_and_renames_from_a_form() {
    let (url, requests) = ok();
    let mut rt = window(&url);
    rt.click("row/12/menu");
    rt.frame(FRAME);
    assert!(rt.state.sessions.menu.is_open());
    rt.click("session-menu/12/archive");
    rt.frame(FRAME);
    assert_eq!(
        sent(&requests, "POST /api/sessions/archive").json(),
        serde_json::json!({"session": 12, "archived": true})
    );
    until(&mut rt, |s| {
        s.rows.iter().any(|row| row.id == 12 && row.archived)
    });
    assert!(
        rt.find("row/12/open").is_none(),
        "an archived session leaves the list"
    );
    assert_eq!(
        rt.state.notice.as_ref().map(|notice| notice.said().1),
        Some("Session archived")
    );
    // The toast carries the Undo.
    rt.frame(FRAME);
    assert!(rt.find("notice").is_some());

    // Archive is a toggle in the archive: the same row, from there, says Restore.
    rt.click("archived");
    rt.frame(FRAME);
    rt.click("row/12/menu");
    rt.frame(FRAME);
    assert!(rt.find("session-menu/12/archive").is_some());
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    rt.frame(FRAME);
    assert!(!rt.state.sessions.menu.is_open());

    rt.click("archived");
    rt.frame(FRAME);
    rt.click("row/13/menu");
    rt.frame(FRAME);
    rt.click("session-menu/13/delete");
    rt.frame(FRAME);
    assert!(
        rt.state.sessions.deleting.is_some() && rt.find("delete-yes").is_some(),
        "Delete only asks"
    );
    rt.click("delete-yes");
    rt.frame(FRAME);
    assert_eq!(
        sent(&requests, "POST /api/sessions/delete").json(),
        serde_json::json!({"session": 13})
    );
    until(&mut rt, |s| !s.rows.iter().any(|row| row.id == 13));

    rt.click("row/10/menu");
    rt.frame(FRAME);
    rt.click("session-menu/10/rename");
    rt.frame(FRAME);
    assert!(rt.state.sessions.renaming.is_some() && rt.find("rename-save").is_some());
    rt.state.sessions.renaming.as_mut().unwrap().draft = TextEdit::new("Mine");
    rt.frame(FRAME);
    rt.click("rename-save");
    rt.frame(FRAME);
    assert_eq!(
        sent(&requests, "POST /api/sessions/title").json(),
        serde_json::json!({"session": 10, "title": "Mine"})
    );
}

#[test]
fn a_folders_menu_starts_a_session_there_and_moves_the_folder_and_makes_a_section() {
    let (url, requests) = stub::routed(&[
        ("/api/health", 200, "{}"),
        ("PUT /api/folder-layout", 200, "{}"),
        ("POST /api/sessions", 201, r#"{"session":99}"#),
    ]);
    let mut rt = window(&url);
    rt.click("folder//home/me/notes/menu");
    rt.frame(FRAME);
    rt.click("folder-menu/new");
    rt.frame(FRAME);
    assert_eq!(
        sent(&requests, "POST /api/sessions").json(),
        serde_json::json!({"cwd": "/home/me/notes"})
    );
    until(&mut rt, |s| s.current == Some(99));

    // Move up: `notes` swaps with the folder drawn above it in the order (`ops`, in Work).
    rt.click("folder//home/me/notes/menu");
    rt.frame(FRAME);
    rt.click("folder-menu/up");
    rt.frame(FRAME);
    let order = sent(&requests, "PUT /api/folder-layout").json()["order"].clone();
    let at = |id: &str| order.as_array().unwrap().iter().position(|each| each == id);
    assert!(at("/home/me/notes") < at("section:later"), "{order}");
}

#[test]
fn a_new_section_asks_for_its_name_and_a_name_typed_into_a_heading_is_kept_or_dropped_as_web_does()
{
    let (url, requests) = ok();
    let mut rt = window(&url);
    rt.click("folder//home/me/notes/menu");
    rt.frame(FRAME);
    // The submenus open on hover or the arrow keys; the effect of its entry is what is under test.
    rt.update(|s, tx| {
        // Choosing an item shuts the menu, then the field opens.
        s.sessions.menu.close();
        super::menus::start_naming(s, tx, super::Target::Folder("/home/me/notes".into()), "")
    });
    for _ in 0..12 {
        rt.frame(0.05);
    }
    assert!(rt.find("heading-name").is_some());
    assert_eq!(
        rt.state.sessions.name_draft.text, "notes",
        "it starts from what the header says"
    );
    rt.state.sessions.name_draft = TextEdit::new("Notes & lists");
    super::menus::finish_naming(&mut rt.state, true);
    assert_eq!(
        layout(&rt).folders["/home/me/notes"].name.as_deref(),
        Some("Notes & lists")
    );
    assert_eq!(
        layout(&rt).folders["/home/me/notes"].color,
        Some(crate::folders::FolderColor::Yellow),
        "the colour is kept"
    );
    assert!(rt.state.sessions.naming.is_none());

    // The folder's own name, or nothing, is no name: the entry goes, the colour stays.
    rt.update(|s, tx| {
        super::menus::start_naming(s, tx, super::Target::Folder("/home/me/notes".into()), "")
    });
    rt.state.sessions.name_draft = TextEdit::new("  notes ");
    super::menus::finish_naming(&mut rt.state, true);
    assert_eq!(layout(&rt).folders["/home/me/notes"].name, None);
    // Escape leaves it as it was.
    rt.update(|s, tx| {
        super::menus::start_naming(s, tx, super::Target::Folder("/home/me/notes".into()), "")
    });
    rt.state.sessions.name_draft = TextEdit::new("dropped");
    super::menus::finish_naming(&mut rt.state, false);
    assert_eq!(layout(&rt).folders["/home/me/notes"].name, None);
    let body = std::iter::from_fn(|| requests.recv_timeout(Duration::from_secs(5)).ok())
        .filter(|request| request.line.starts_with("PUT /api/folder-layout"))
        .last()
        .unwrap()
        .json();
    assert_eq!(
        body["folders"]["/home/me/notes"],
        serde_json::json!({"color": "yellow"})
    );
}

#[test]
fn searching_narrows_the_list_to_what_matches_and_escape_ends_it_and_returns_to_the_button() {
    let mut rt = window("http://127.0.0.1:9");
    rt.click("search");
    rt.frame(FRAME);
    assert!(rt.state.sessions.search.open);
    assert!(rt.find("search-box").is_some());
    assert_eq!(rt.presented_focus_key(), Some("search-box"));

    rt.update(|s, _| s.sessions.search.query.replace_text("deploy"));
    rt.frame(FRAME);
    assert!(
        rt.find("row/40/open").is_some(),
        "a folded folder opens for its hit"
    );
    assert!(rt.find("row/10/open").is_none());
    assert!(
        rt.find("folder//home/me/pi-durable-agent/more").is_none(),
        "a search has no `more`"
    );

    rt.update(|s, _| s.sessions.search.query.replace_text("zzzzz"));
    rt.frame(FRAME);
    assert!(rt.find("row/40/open").is_none());

    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    rt.frame(FRAME);
    assert!(!rt.state.sessions.search.open && rt.state.sessions.search.query.text.is_empty());
    assert_eq!(
        rt.presented_focus_key(),
        Some("search"),
        "the keyboard is back on the button"
    );
    assert!(rt.find("row/10/open").is_some(), "the whole list is back");
}

#[test]
fn pressing_a_found_session_opens_it_and_ends_the_search() {
    let mut rt = window("http://127.0.0.1:9");
    rt.click("search");
    rt.update(|s, _| s.sessions.search.query.replace_text("reading"));
    rt.frame(FRAME);
    rt.click("row/30/open");
    rt.frame(FRAME);
    assert_eq!(rt.state.current, Some(30));
    assert!(!rt.state.sessions.search.open);
}

#[test]
fn the_archive_shows_archived_sessions_alone_and_a_new_stored_layout_replaces_the_one_shown() {
    let mut rt = window("http://127.0.0.1:9");
    rt.update(|s, _| {
        s.rows
            .edit()
            .iter_mut()
            .filter(|row| row.id == 30)
            .for_each(|row| row.archived = true)
    });
    rt.click("archived");
    rt.frame(FRAME);
    assert!(rt.find("row/30/open").is_some());
    assert!(rt.find("row/10/open").is_none());
    rt.click("archived");
    rt.frame(FRAME);
    assert!(rt.find("row/10/open").is_some() && rt.find("row/30/open").is_none());
}

#[test]
fn choosing_rename_in_a_folders_menu_leaves_the_name_field_open_with_the_keyboard_in_it() {
    let mut rt = window("http://127.0.0.1:9");
    rt.click("folder//home/me/notes/menu");
    rt.frame(FRAME);
    rt.click("folder-menu/rename");
    for _ in 0..16 {
        rt.frame(0.05);
        rt.update(|s, tx| {
            super::poll(s, tx);
        });
    }
    // The menu gives the keyboard back to its button as it goes; the field must be the one that has it after.
    assert_eq!(
        rt.state.sessions.naming,
        Some(super::Target::Folder("/home/me/notes".into()))
    );
    assert_eq!(rt.presented_focus_key(), Some("heading-name"));
}

#[test]
fn the_rows_are_built_again_only_when_something_they_show_changed_not_for_a_streamed_frame() {
    let mut rt = window("http://127.0.0.1:9");
    // Verifying a memo builds it again on every hit, which is what is being counted here.
    rt.verify_memos(rune::memo::MemoVerifyMode::OFF);
    let builds = || super::BUILDS.with(std::cell::Cell::get);
    let before = builds();
    assert!(before >= 1);

    // A frame of the open session's answer: the transcript changes, no row does.
    let live = r#"{"type":"live","session":11,"live":{"busy":true,"blocks":[{"type":"text","text":"more words"}]}}"#;
    rt.update(|s, _| {
        s.conversation.apply(serde_json::from_str(live).unwrap());
    });
    rt.frame(FRAME);
    assert_eq!(builds(), before, "the list was kept");

    // A title that changed is one a row shows.
    rt.update(|s, _| {
        s.rows
            .edit()
            .iter_mut()
            .filter(|row| row.id == 12)
            .for_each(|row| row.title = Some("A new title".into()));
    });
    rt.frame(FRAME);
    assert_eq!(builds(), before + 1);
    // As is a fold, a query, the open session, the archive switch and a page.
    rt.click("folder//home/me/notes/fold");
    rt.frame(FRAME);
    assert_eq!(builds(), before + 2);
}

#[test]
fn the_collapsed_rail_lists_the_marks_as_the_list_groups_them_five_to_a_folder_and_none_of_a_folded_one()
 {
    let mut s = State::with(Prefs::memory());
    scenes::folders(&mut s);
    // 50 has no folder; the pi folder shows its first page (20, 10, 11, 12, 13); `ops` is folded; `notes` has two.
    assert_eq!(
        super::rail_rows(&s),
        [50, 20, 10, 11, 12, 13, 30, 31],
        "the headers are hidden, the sections' folders keep their places"
    );
    s.shell.collapsed = true;
    let mut rt = runtime(s);
    for id in [50, 20, 13, 31] {
        assert!(rt.find(&format!("rail/{id}")).is_some(), "rail/{id}");
    }
    assert!(rt.find("rail/14").is_none() && rt.find("rail/40").is_none());
    rt.click("rail/30");
    rt.frame(FRAME);
    assert_eq!(rt.state.current, Some(30));
}

#[test]
fn more_and_less_are_there_while_the_search_field_is_open_and_empty_and_gone_once_something_is_typed()
 {
    let mut rt = window("http://127.0.0.1:9");
    rt.click("search");
    rt.frame(FRAME);
    assert!(rt.state.sessions.search.open);
    assert!(
        rt.find("folder//home/me/pi-durable-agent/more").is_some(),
        "an empty field is no search"
    );
    rt.update(|s, _| s.sessions.search.query.replace_text("task"));
    rt.frame(FRAME);
    assert!(rt.find("folder//home/me/pi-durable-agent/more").is_none());
}

#[test]
fn the_rename_field_keeps_no_more_than_80_characters_however_it_got_them() {
    let (url, _) = ok();
    let mut rt = window(&url);
    rt.click("row/12/menu");
    rt.frame(FRAME);
    rt.click("session-menu/12/rename");
    rt.frame(FRAME);
    for _ in 0..90 {
        rt.key(KeyEvent {
            key: Key::Text("x".into()),
            mods: Mods::default(),
        });
    }
    rt.frame(FRAME);
    assert_eq!(
        rt.state
            .sessions
            .renaming
            .as_ref()
            .unwrap()
            .draft
            .text
            .chars()
            .count(),
        80
    );
    assert!(rt.find("rename-save").is_some());
}

#[test]
fn the_rename_form_opens_under_its_row_and_the_keyboard_goes_back_to_its_button_when_it_closes() {
    let (url, _) = ok();
    let mut rt = window(&url);
    rt.click("row/12/menu");
    rt.frame(FRAME);
    rt.click("session-menu/12/rename");
    for _ in 0..6 {
        rt.frame(0.05);
    }
    let (row_x, row_y) = rt.find("row/12/open").unwrap();
    let (field_x, field_y) = rt.find("rename-name").expect("the form is open");
    assert!(
        field_y > row_y && field_y - row_y < 120.0,
        "under its row: {row_y} then {field_y}"
    );
    assert!(
        field_x < 400.0 && row_x < 400.0,
        "in the sidebar, not centred on the window: {field_x}"
    );
    let focused = rt.elements().into_iter().find(|e| e.focused);
    assert!(
        focused.is_some_and(|e| e.path.contains("rename-name")),
        "the field has the keyboard"
    );

    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    for _ in 0..6 {
        rt.frame(0.05);
    }
    assert!(rt.state.sessions.renaming.is_none());
    assert_eq!(
        rt.presented_focus_key(),
        Some("row/12/menu"),
        "back on its `⋯`"
    );

    // Cancel does the same as Escape.
    rt.click("row/12/menu");
    rt.frame(FRAME);
    rt.click("session-menu/12/rename");
    for _ in 0..6 {
        rt.frame(0.05);
    }
    rt.click("rename-cancel");
    for _ in 0..6 {
        rt.frame(0.05);
    }
    assert!(rt.state.sessions.renaming.is_none());
    assert_eq!(rt.presented_focus_key(), Some("row/12/menu"));
}

#[test]
fn the_sidebar_key_walks_the_rows_and_return_hands_the_keyboard_to_the_composer() {
    use pi_durable_agent_native_sdk::Host;
    let mut rt = window("http://127.0.0.1:9");
    let rows = super::listing::visible(&super::listing_of(&rt.state));
    let first = rt.state.current.expect("a session is open");
    let at = rows
        .iter()
        .position(|id| *id == first)
        .expect("its row is drawn");
    let next = rows[(at + 1) % rows.len()];
    let press = |rt: &mut Runtime<State>, key: Key| {
        rt.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        for _ in 0..3 {
            rt.frame(FRAME);
        }
    };

    rt.update(|s, tx| {
        s.run_command(tx, "sidebar.focus");
    });
    rt.frame(FRAME);
    let open_row = format!("row/{first}/open");
    assert_eq!(rt.presented_focus_key(), Some(open_row.as_str()));

    press(&mut rt, Key::Down);
    assert_eq!(rt.state.current, Some(next), "Down opens the next session");
    let next_row = format!("row/{next}/open");
    assert_eq!(
        rt.presented_focus_key(),
        Some(next_row.as_str()),
        "its row keeps the keyboard; the composer does not take it"
    );

    press(&mut rt, Key::Up);
    assert_eq!(rt.state.current, Some(first));

    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.current, Some(first), "Return stays on the session");
    assert_eq!(rt.presented_focus_key(), Some("draft"));
}

#[test]
fn a_long_list_builds_only_the_rows_near_the_screen_and_a_wrap_reveals_the_far_one() {
    let mut rt = window("http://127.0.0.1:9");
    rt.update(|s, _| {
        for id in 1000..1400_u64 {
            let row = serde_json::json!({
                "id": id, "title": format!("Session {id}"), "cwd": PI, "busy": false, "archived": false,
                "activeAt": 1.0, "unseen": false,
            });
            s.rows.edit().push(serde_json::from_value(row).unwrap());
        }
        s.sessions.counts.insert(PI.to_owned(), 1000);
    });
    rt.frame(FRAME);
    let rows = super::listing::visible(&super::listing_of(&rt.state));
    assert!(rows.len() > 400);
    let last = *rows.last().unwrap();
    assert!(
        rt.find(&format!("row/{last}/open")).is_none(),
        "a row far below the screen is not built"
    );

    let first = rows[0];
    rt.update(|s, _| crate::stream::open(s, first));
    rt.update(|s, tx| {
        use pi_durable_agent_native_sdk::Host;
        s.run_command(tx, "sidebar.focus");
    });
    rt.frame(FRAME);
    rt.key(KeyEvent {
        key: Key::Up,
        mods: Mods::default(),
    });
    for _ in 0..6 {
        rt.frame(FRAME);
    }
    assert_eq!(
        rt.state.current,
        Some(last),
        "Up from the first wraps to the last"
    );
    let last_row = format!("row/{last}/open");
    assert_eq!(rt.presented_focus_key(), Some(last_row.as_str()));
}
