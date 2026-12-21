use std::time::{Duration, Instant};

use rune::{Env, Key, KeyEvent, Mods, Runtime};

use super::*;
use crate::api::{Dir, Servers};
use crate::prefs::Prefs;
use crate::shell::view;
use crate::stream::answers;
use crate::{scenes, stub};

fn page(path: &str, parent: Option<&str>, names: &[&str]) -> FolderPage {
    FolderPage {
        path: path.into(),
        parent: parent.map(str::to_owned),
        home: "/home/me".into(),
        dirs: names
            .iter()
            .map(|name| Dir {
                name: (*name).into(),
                path: format!("{}/{name}", path.trim_end_matches('/')),
            })
            .collect(),
    }
}

// What the picker's keys do over rows is `web/test/folder-picker-keys.test.ts`, on the same cases.

#[test]
fn the_parent_is_one_step_up_and_none_at_the_root_or_for_a_path_with_nothing_above_it() {
    assert_eq!(parent_of("/projects/app").as_deref(), Some("/projects"));
    assert_eq!(parent_of("/projects/app/").as_deref(), Some("/projects"));
    assert_eq!(parent_of("/projects").as_deref(), Some("/"));
    assert_eq!(parent_of("/"), None);
    assert_eq!(parent_of(""), None);
    assert_eq!(parent_of("app"), None);
    assert_eq!(bare_folder("/a/b//"), "/a/b");
    assert_eq!(bare_folder("/"), "/");
}

#[test]
fn a_breadcrumb_names_each_step_with_the_path_up_to_it() {
    assert_eq!(
        crumbs("/home/me"),
        [
            ("home".into(), "/home".into()),
            ("me".into(), "/home/me".into())
        ]
    );
    assert!(crumbs("/").is_empty());
}

#[test]
fn the_arrows_step_one_row_wrap_at_both_ends_and_start_at_the_top_going_down_and_the_bottom_going_up()
 {
    let rows: Vec<String> = ["/one", "/two", "/three"].map(str::to_owned).to_vec();
    assert_eq!(next_row(&rows, Some("/one"), 1).as_deref(), Some("/two"));
    assert_eq!(next_row(&rows, Some("/three"), -1).as_deref(), Some("/two"));
    assert_eq!(next_row(&rows, Some("/three"), 1).as_deref(), Some("/one"));
    assert_eq!(next_row(&rows, Some("/one"), -1).as_deref(), Some("/three"));
    // From a star or nowhere: a key that is no row's.
    assert_eq!(next_row(&rows, None, 1).as_deref(), Some("/one"));
    assert_eq!(next_row(&rows, Some("star"), -1).as_deref(), Some("/three"));
    assert_eq!(next_row(&[], None, 1), None);
}

#[test]
fn it_opens_on_the_folder_of_the_session_one_up_and_that_folders_own_row_is_where_the_caret_is_and_where_enter_starts()
 {
    let mut browse = Browse::new("/home/me/app", vec![]);
    assert_eq!(
        (browse.path.as_str(), browse.about.as_deref()),
        ("/home/me", Some("/home/me/app"))
    );
    assert!(
        !browse.fresh(),
        "nothing is read yet: the rows on screen name no folder"
    );
    assert_eq!(browse.here(), "/home/me/app");

    let answer = page("/home/me", Some("/home"), &["app", "notes"]);
    assert_eq!(browse.land("/home/me", false, Ok(answer)), Land::Shown);
    assert!(browse.fresh());
    assert_eq!(browse.row_after_land().as_deref(), Some("/home/me/app"));
    // Nothing picked, the folder on screen is where Enter starts; a picked row is.
    assert_eq!(browse.here(), "/home/me");
    browse.selected = Some("/home/me/notes".into());
    assert_eq!(browse.here(), "/home/me/notes");
    // A row the lists no longer offer is no target.
    browse.selected = Some("/gone".into());
    assert_eq!(browse.here(), "/home/me");
}

#[test]
fn moving_leaves_the_opening_folder_and_coming_back_up_lands_on_the_folder_left() {
    let mut browse = Browse::new("/home/me/app", vec![]);
    browse.land(
        "/home/me",
        false,
        Ok(page("/home/me", Some("/home"), &["app"])),
    );
    browse.go("/home/me/app");
    assert_eq!(
        (
            browse.about.clone(),
            browse.selected.clone(),
            browse.came_from.clone()
        ),
        (None, None, None)
    );
    assert!(!browse.fresh(), "the rows on screen are the folder before");
    browse.land(
        "/home/me/app",
        false,
        Ok(page("/home/me/app", Some("/home/me"), &["src", "docs"])),
    );
    assert_eq!(
        browse.row_after_land().as_deref(),
        Some("/home/me/app/src"),
        "the first row, as the server sorted them"
    );

    browse.go("/home/me");
    assert_eq!(browse.came_from.as_deref(), Some("/home/me/app"));
    browse.land(
        "/home/me",
        false,
        Ok(page("/home/me", Some("/home"), &["app", "notes"])),
    );
    assert_eq!(browse.row_after_land().as_deref(), Some("/home/me/app"));
}

#[test]
fn an_answer_for_a_path_or_a_hidden_setting_no_longer_asked_for_changes_nothing() {
    let mut browse = Browse::new("/home/me/app", vec![]);
    browse.go("/home/other");
    assert_eq!(
        browse.land("/home/me", false, Ok(page("/home/me", None, &[]))),
        Land::Stale
    );
    browse.hidden = true;
    assert_eq!(
        browse.land("/home/other", false, Ok(page("/home/other", None, &[]))),
        Land::Stale
    );
    assert!(browse.page.is_none());
}

#[test]
fn a_parent_that_cannot_be_read_sends_the_pane_to_the_folder_it_opened_on_and_a_failure_there_says_so()
 {
    let mut browse = Browse::new("/home/me/app", vec![]);
    assert_eq!(
        browse.land("/home/me", false, Err("no".into())),
        Land::Again
    );
    assert_eq!(browse.path, "/home/me/app");
    assert_eq!(
        browse.land("/home/me/app", false, Err("no".into())),
        Land::Shown
    );
    assert!(browse.error && browse.fresh() && browse.page.is_none());
}

#[test]
fn the_folder_it_opened_on_stays_among_the_rows_when_its_parents_list_leaves_it_out() {
    let mut browse = Browse::new("/home/me/.config", vec![]);
    browse.land(
        "/home/me",
        false,
        Ok(page("/home/me", Some("/home"), &["app", "zeta"])),
    );
    let names: Vec<String> = browse.subs().into_iter().map(|dir| dir.name).collect();
    assert_eq!(
        names,
        [".config", "app", "zeta"],
        "hidden, but Enter means it"
    );
}

#[test]
fn recent_folders_are_each_listed_once_and_not_again_among_the_favourites() {
    let mut browse = Browse::new(
        "/a",
        vec!["/a".into(), "/b".into(), "/a".into(), "/c".into()],
    );
    browse.favourites = vec!["/b".into()];
    assert_eq!(browse.recents(), ["/a", "/c"]);
}

fn runtime(state: State) -> Runtime<State> {
    let mut rt = Runtime::new(
        state,
        view,
        (1100.0, 720.0),
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    rt.frame(0.0);
    rt
}

const LISTING: &str = r#"{"path":"/home/me","parent":"/home","home":"/home/me","dirs":[
    {"name":"notes","path":"/home/me/notes"},{"name":"pi","path":"/home/me/pi"}]}"#;

fn served() -> (String, std::sync::mpsc::Receiver<stub::Request>) {
    stub::routed(&[
        (
            "/api/health",
            200,
            r#"{"cwd":"/srv/work","home":"/home/me"}"#,
        ),
        ("GET /api/fs", 200, LISTING),
        (
            "GET /api/favourites",
            200,
            r#"{"folders":["/home/me/notes"]}"#,
        ),
        ("PUT /api/favourites", 200, "{}"),
        ("POST /api/sessions", 201, r#"{"session":9}"#),
    ])
}

fn until(rt: &mut Runtime<State>, done: impl Fn(&State) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done(&rt.state) && Instant::now() < deadline {
        rt.update(|s, tx| {
            answers(s, tx);
        });
        rt.frame(1.0 / 60.0);
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(done(&rt.state), "the answer did not arrive");
}

fn fresh(s: &State) -> bool {
    matches!(&s.folder_picker, FolderPicker::Open(browse) if browse.fresh() && browse.favourites_loaded)
}

fn open_window() -> (Runtime<State>, std::sync::mpsc::Receiver<stub::Request>) {
    let (url, requests) = served();
    let mut s = State::with(Prefs::memory());
    scenes::sample(&mut s);
    s.servers = Servers::new(&url, None);
    let mut rt = runtime(s);
    // The plus of the sidebar and Home's New session both ask for the folder.
    rt.click("new-session");
    rt.frame(1.0 / 60.0);
    (rt, requests)
}

#[test]
fn the_plus_opens_the_picker_on_the_open_sessions_folder_one_up_and_open_starts_a_session_where_the_caret_is()
 {
    let (mut rt, requests) = open_window();
    until(&mut rt, fresh);
    let listing = std::iter::from_fn(|| requests.recv_timeout(Duration::from_secs(10)).ok())
        .find(|request| request.line.starts_with("GET /api/fs"))
        .expect("the folder was read");
    assert_eq!(
        listing.line, "GET /api/fs?path=%2Fhome%2Fme&hidden=0 HTTP/1.1",
        "the folder one up from /home/me/pi"
    );

    // The caret lands on the row of the folder it opened on, which is therefore the selection.
    rt.update(|_, tx| tx.focus(dir_key("/home/me/pi"), true));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state_browse().selected.as_deref(), Some("/home/me/pi"));
    assert_eq!(rt.state_browse().here(), "/home/me/pi");

    rt.click("pick/open");
    rt.frame(1.0 / 60.0);
    assert!(matches!(rt.state.folder_picker, FolderPicker::Closed));
    let request = std::iter::from_fn(|| requests.recv_timeout(Duration::from_secs(10)).ok())
        .find(|request| request.line.starts_with("POST /api/sessions"))
        .expect("a session was asked for");
    assert_eq!(request.json(), serde_json::json!({"cwd": "/home/me/pi"}));
    until(&mut rt, |s| s.current == Some(9));
}

trait Browsing {
    fn state_browse(&self) -> &Browse;
}

impl Browsing for Runtime<State> {
    fn state_browse(&self) -> &Browse {
        match &self.state.folder_picker {
            FolderPicker::Open(browse) => browse,
            _ => panic!("the picker is not open"),
        }
    }
}

#[test]
fn the_keys_go_down_the_list_right_into_a_folder_left_back_up_and_enter_starts_there() {
    let (mut rt, requests) = open_window();
    until(&mut rt, fresh);
    rt.update(|_, tx| tx.focus(dir_key("/home/me/notes"), true));
    rt.frame(1.0 / 60.0);
    let press = |rt: &mut Runtime<State>, key: Key| {
        rt.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        rt.frame(1.0 / 60.0);
    };
    press(&mut rt, Key::Down);
    assert_eq!(
        rt.presented_focus_key().map(str::to_owned),
        Some(dir_key("/home/me/pi"))
    );
    press(&mut rt, Key::Down);
    assert_eq!(
        rt.presented_focus_key().map(str::to_owned),
        Some(dir_key("/home/me/notes")),
        "it wraps"
    );

    // Right opens the folder under the caret.
    press(&mut rt, Key::Right);
    assert_eq!(rt.state_browse().path, "/home/me/notes");
    assert!(!rt.state_browse().fresh(), "its rows are not here yet");
    // A key pressed meanwhile answers nothing.
    press(&mut rt, Key::Enter);
    assert!(matches!(rt.state.folder_picker, FolderPicker::Open(_)));
    until(&mut rt, fresh);
    // Left goes back up, and the caret returns to the folder it left.
    rt.update(|_, tx| tx.focus(dir_key("/home/me/notes"), true));
    rt.frame(1.0 / 60.0);
    press(&mut rt, Key::Left);
    assert_eq!(rt.state_browse().path, "/home");
    drop(requests);
}

#[test]
fn a_star_saves_the_favourites_only_once_the_stored_ones_are_here() {
    let (url, requests) = served();
    let mut s = State::with(Prefs::memory());
    scenes::sample(&mut s);
    s.servers = Servers::new(&url, None);
    s.folder_picker = FolderPicker::Open(Box::new(Browse::new(
        "/home/me/pi",
        vec!["/home/me/pi".into()],
    )));
    // Before the stored list has come, a star would save one folder over all of them.
    toggle_favourite(&mut s, "/home/me/pi");
    assert!(requests.recv_timeout(Duration::from_millis(400)).is_err());

    let FolderPicker::Open(browse) = &mut s.folder_picker else {
        unreachable!()
    };
    browse.favourites = vec!["/home/me/notes".into()];
    browse.favourites_loaded = true;
    toggle_favourite(&mut s, "/home/me/pi");
    let put = std::iter::from_fn(|| requests.recv_timeout(Duration::from_secs(10)).ok())
        .find(|request| request.line.starts_with("PUT /api/favourites"))
        .unwrap();
    assert_eq!(
        put.json(),
        serde_json::json!({"folders": ["/home/me/notes", "/home/me/pi"]})
    );
    toggle_favourite(&mut s, "/home/me/notes");
    let put = std::iter::from_fn(|| requests.recv_timeout(Duration::from_secs(10)).ok())
        .find(|request| request.line.starts_with("PUT /api/favourites"))
        .unwrap();
    assert_eq!(put.json(), serde_json::json!({"folders": ["/home/me/pi"]}));
}

#[test]
fn with_no_session_to_start_from_the_picker_asks_where_the_server_runs() {
    let (url, requests) = served();
    let mut s = State::with(Prefs::memory());
    s.servers = Servers::new(&url, None);
    open(&mut s);
    assert!(matches!(s.folder_picker, FolderPicker::Starting));
    let mut rt = runtime(s);
    until(&mut rt, |s| {
        matches!(&s.folder_picker, FolderPicker::Open(_))
    });
    assert_eq!(rt.state_browse().about.as_deref(), Some("/srv/work"));
    until(&mut rt, fresh);
    let asked = std::iter::from_fn(|| requests.recv_timeout(Duration::from_secs(10)).ok())
        .find(|request| request.line.starts_with("GET /api/fs"))
        .unwrap();
    assert_eq!(asked.line, "GET /api/fs?path=%2Fsrv&hidden=0 HTTP/1.1");
}

#[test]
fn show_hidden_asks_again_with_the_dot_folders_and_cancel_closes_without_a_session() {
    let (mut rt, requests) = open_window();
    until(&mut rt, fresh);
    set_hidden(&mut rt.state, true);
    let again = std::iter::from_fn(|| requests.recv_timeout(Duration::from_secs(10)).ok())
        .find(|request| {
            request.line.starts_with("GET /api/fs") && request.line.contains("hidden=1")
        })
        .expect("the list was read again with the hidden ones");
    assert!(again.line.contains("path=%2Fhome%2Fme"));
    rt.click("pick/cancel");
    rt.frame(1.0 / 60.0);
    assert!(matches!(rt.state.folder_picker, FolderPicker::Closed));
    assert!(!rt.state.created.is_busy());
}

#[test]
fn a_first_ask_starts_from_the_session_opened_last_when_none_is_open_as_web_does() {
    let (url, _requests) = served();
    let mut s = State::with(Prefs::memory());
    scenes::sample(&mut s);
    s.servers = Servers::new(&url, None);
    s.current = None;
    // Row 2 has no folder; row 1 does, and it is the one worked in last.
    s.last_session = Some(1);
    open(&mut s);
    let FolderPicker::Open(browse) = &s.folder_picker else {
        panic!("it opened at once from the row's folder")
    };
    assert_eq!(browse.about.as_deref(), Some("/home/me/pi"));
}

#[test]
fn a_folder_with_no_rows_still_answers_the_keys_left_goes_up_and_enter_starts_there() {
    let (url, requests) = stub::routed(&[
        ("/api/health", 200, "{}"),
        (
            "GET /api/fs",
            200,
            r#"{"path":"/home/me/empty","parent":"/home/me","home":"/home/me","dirs":[]}"#,
        ),
        ("GET /api/favourites", 200, r#"{"folders":[]}"#),
        ("POST /api/sessions", 201, r#"{"session":9}"#),
    ]);
    let mut s = State::with(Prefs::memory());
    scenes::sample(&mut s);
    s.servers = Servers::new(&url, None);
    s.folder_picker = FolderPicker::Open(Box::new(Browse::new("/home/me/empty/x", vec![])));
    let FolderPicker::Open(browse) = &mut s.folder_picker else {
        unreachable!()
    };
    browse.refocus = false;
    fetch(&mut s);
    let mut rt = runtime(s);
    until(
        &mut rt,
        |s| matches!(&s.folder_picker, FolderPicker::Open(browse) if browse.fresh()),
    );
    rt.update(|_, tx| tx.focus("pick/right", true));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.presented_focus_key(), Some("pick/right"));
    let press = |rt: &mut Runtime<State>, key: Key, shift: bool| {
        rt.key(KeyEvent {
            key,
            mods: Mods {
                shift,
                ..Mods::default()
            },
        });
        rt.frame(1.0 / 60.0);
    };
    // Shift+Tab goes back to the left list, to the row the caret last stood on there.
    rt.update(|_, tx| tx.focus("pick/left/root", true));
    rt.frame(1.0 / 60.0);
    rt.update(|_, tx| tx.focus("pick/right", true));
    rt.frame(1.0 / 60.0);
    press(&mut rt, Key::Tab, true);
    assert_eq!(rt.presented_focus_key(), Some("pick/left/root"));
    rt.update(|_, tx| tx.focus("pick/right", true));
    rt.frame(1.0 / 60.0);

    press(&mut rt, Key::Left, false);
    assert_eq!(rt.state_browse().path, "/home/me");
    until(
        &mut rt,
        |s| matches!(&s.folder_picker, FolderPicker::Open(browse) if browse.fresh()),
    );
    rt.update(|_, tx| tx.focus("pick/right", true));
    rt.frame(1.0 / 60.0);
    press(&mut rt, Key::Enter, false);
    assert!(matches!(rt.state.folder_picker, FolderPicker::Closed));
    let post = std::iter::from_fn(|| requests.recv_timeout(Duration::from_secs(10)).ok())
        .find(|request| request.line.starts_with("POST /api/sessions"))
        .unwrap();
    // Enter starts where the pane is (the stub answers every read with the same folder).
    assert_eq!(post.json()["cwd"], "/home/me/empty");
}

#[test]
fn stars_are_written_in_order_by_one_writer_and_a_failed_write_says_so() {
    let (url, requests) = served();
    let mut s = State::with(Prefs::memory());
    scenes::sample(&mut s);
    s.servers = Servers::new(&url, None);
    let mut browse = Browse::new("/home/me/pi", vec![]);
    browse.favourites_loaded = true;
    s.folder_picker = FolderPicker::Open(Box::new(browse));
    for folder in ["/a", "/b", "/c"] {
        toggle_favourite(&mut s, folder);
    }
    s.sessions.close();
    let last = std::iter::from_fn(|| requests.recv_timeout(Duration::from_millis(500)).ok())
        .filter(|request| request.line.starts_with("PUT /api/favourites"))
        .last()
        .expect("the list was written");
    assert_eq!(
        last.json(),
        serde_json::json!({"folders": ["/a", "/b", "/c"]}),
        "the newest list is the last one written"
    );

    let mut s = State::with(Prefs::memory());
    s.servers = Servers::new("http://127.0.0.1:9", None);
    let mut browse = Browse::new("/home/me/pi", vec![]);
    browse.favourites_loaded = true;
    s.folder_picker = FolderPicker::Open(Box::new(browse));
    toggle_favourite(&mut s, "/a");
    let deadline = Instant::now() + Duration::from_secs(10);
    while s.notice.is_none() && Instant::now() < deadline {
        answers(&mut s, &mut rune::Tx::default());
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        s.notice.as_ref().map(|notice| notice.said()),
        Some((
            crate::composer::notice::Tone::Error,
            "Could not save the favourites."
        ))
    );
}

#[test]
fn a_folder_an_option_leaves_out_is_offered_nowhere_but_the_one_the_picker_opened_on_stays() {
    let mut browse = Browse::new(
        "/home/me/app-wt",
        vec!["/home/me/notes-wt".into(), "/home/me/app".into()],
    );
    let answer = page("/home/me", Some("/home"), &["app", "app-wt", "notes-wt"]);
    assert_eq!(browse.land("/home/me", false, Ok(answer)), Land::Shown);
    browse.favourites = vec!["/home/me/notes-wt".into()];
    browse.left_out = ["/home/me/app-wt", "/home/me/notes-wt"]
        .map(str::to_owned)
        .into();

    let subs: Vec<String> = browse.subs().into_iter().map(|dir| dir.path).collect();
    // The folder the picker opened on stays: Enter means it, worktree or not.
    assert_eq!(subs, ["/home/me/app", "/home/me/app-wt"]);
    assert_eq!(browse.recents(), [&"/home/me/app".to_owned()]);
    browse.selected = Some("/home/me/notes-wt".into());
    assert_eq!(browse.here(), "/home/me", "a folder left out is no target");
}

/// A half with one new-session option: it leaves `/home/me/notes` out of the lists, and places a session in
/// `/home/me/made` or fails, as `place_fails` says.
fn optioned(url: &str, place_fails: bool) -> State {
    use pi_durable_agent_native_sdk::{Half, NewSessionOption, Place};
    let mut s = State::with(Prefs::memory());
    scenes::sample(&mut s);
    s.servers = Servers::new(url, None);
    let place: fn(&State) -> Option<Place> = if place_fails {
        |_| Some(Box::new(|_, _| Err("Name taken.".to_owned())))
    } else {
        |_| Some(Box::new(|_, cwd: &str| Ok(format!("{cwd}/made"))))
    };
    s.halves = vec![(
        "option",
        Half {
            new_session: vec![NewSessionOption {
                id: "where",
                view: |_, _, _| rune::el(),
                blocked: |_| None,
                omit: Some(|_, folders| {
                    Ok(folders
                        .iter()
                        .filter(|folder| folder.ends_with("/notes"))
                        .cloned()
                        .collect())
                }),
                place,
            }],
            ..Half::default()
        },
    )];
    s.settings.extensions.rows = Some(vec![crate::protocol::ExtensionInfo {
        name: "option".into(),
        title: "Option".into(),
        description: String::new(),
        toggle: true,
        enabled: true,
        installed: true,
        error: None,
    }]);
    let mut browse = Browse::new("/home/me/pi", vec![]);
    browse.refocus = false;
    s.folder_picker = FolderPicker::Open(Box::new(browse));
    fetch(&mut s);
    s
}

fn listed(s: &State) -> bool {
    matches!(&s.folder_picker, FolderPicker::Open(browse) if browse.fresh())
}

#[test]
fn an_option_leaves_folders_out_of_the_lists_and_says_where_the_session_starts() {
    let (url, requests) = served();
    let mut rt = runtime(optioned(&url, false));
    until(&mut rt, listed);
    rt.update(|s, _| offer(s));
    until(
        &mut rt,
        |s| matches!(&s.folder_picker, FolderPicker::Open(browse) if browse.left_out.contains("/home/me/notes")),
    );
    let subs: Vec<String> = rt
        .state_browse()
        .subs()
        .into_iter()
        .map(|dir| dir.path)
        .collect();
    assert_eq!(
        subs,
        ["/home/me/pi"],
        "the favourite /home/me/notes is left out of the listing too"
    );

    rt.update(|s, _| open_in(s, "/home/me/pi"));
    until(&mut rt, |s| matches!(s.folder_picker, FolderPicker::Closed));
    let created = std::iter::from_fn(|| requests.recv_timeout(Duration::from_secs(10)).ok())
        .find(|request| request.line.starts_with("POST /api/sessions"))
        .expect("a session was asked for");
    assert_eq!(created.json()["cwd"], "/home/me/pi/made");
}

#[test]
fn an_option_that_cannot_place_keeps_the_picker_open_and_says_why() {
    let (url, _requests) = served();
    let mut rt = runtime(optioned(&url, true));
    until(&mut rt, listed);
    rt.update(|s, _| open_in(s, "/home/me/pi"));
    until(
        &mut rt,
        |s| matches!(&s.folder_picker, FolderPicker::Open(browse) if browse.problem.is_some()),
    );
    let browse = rt.state_browse();
    assert_eq!(browse.problem, Some(("where", "Name taken.".to_owned())));
    assert!(!browse.opening, "Open can be pressed again");
}
