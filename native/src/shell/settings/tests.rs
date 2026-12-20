use std::sync::Arc;
use std::time::{Duration, Instant};

use rune::{Env, Key, KeyEvent, Mods, Runtime, Tx};

use super::server::{self, parse};
use super::{appearance, extensions, extensions_dialog};
use crate::api::Servers;
use crate::composer::notice::Tone;
use crate::diff::DiffLayout;
use crate::prefs::Prefs;
use crate::protocol::ExtensionInfo;
use crate::scenes;
use crate::shell;
use crate::state::State;
use crate::stream::{self, answers};
use crate::stub;
use crate::theme::Flavour;
use crate::width::Width;

const DESKTOP: (f32, f32) = (1100.0, 720.0);
const FRAME: f64 = 1.0 / 60.0;

/// A prefs file of its own in a folder of its own, which a test reads back to see what was kept.
fn file(name: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("pi-durable-settings-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("prefs.json")
}

/// The app's window, with a stale key or a stale memo failing the test as they do in the real app's checks.
fn window(state: State) -> Runtime<State> {
    sized(state, DESKTOP)
}

fn sized(state: State, size: (f32, f32)) -> Runtime<State> {
    let mut rt = Runtime::new(
        state,
        shell::view,
        size,
        Env {
            system_dark: true,
            scale: 1.0,
        },
    );
    rt.set_strict_keys(true);
    rt.verify_memos(rune::memo::MemoVerifyMode::STRICT);
    rt.frame(0.0);
    rt
}

fn info(name: &str, title: &str, toggle: bool, enabled: bool) -> ExtensionInfo {
    ExtensionInfo {
        name: name.to_owned(),
        title: title.to_owned(),
        description: format!("what {title} is for"),
        toggle,
        enabled,
        installed: enabled,
        error: None,
    }
}

fn with_rows(s: &mut State) {
    s.settings.extensions.rows = Some(vec![
        info("auto-title", "Auto titles", true, true),
        info("cost-meter", "Cost meter", true, false),
        info("worktrees", "Worktrees", false, true),
    ]);
}

fn until(s: &mut State, done: impl Fn(&State) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done(s) && Instant::now() < deadline {
        answers(s, &mut Tx::default());
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(done(s), "the answer did not arrive");
}

fn row<'a>(s: &'a State, name: &str) -> &'a ExtensionInfo {
    s.settings
        .extensions
        .rows
        .iter()
        .flatten()
        .find(|row| row.name == name)
        .unwrap()
}

#[test]
fn the_sheet_says_the_sessions_model_and_folder_and_switches_only_the_extensions_that_ask_for_one()
{
    let mut state = State::with(Prefs::memory());
    scenes::sample(&mut state);
    with_rows(&mut state);
    let mut rt = window(state);
    rt.click("settings");
    rt.frame(FRAME);

    assert!(rt.find("settings-sheet").is_some());
    assert!(rt.find("settings/model").is_some() && rt.find("settings/folder").is_some());
    assert!(rt.find("ext/auto-title/switch").is_some());
    assert!(rt.find("ext/cost-meter/switch").is_some());
    assert!(
        rt.find("ext/worktrees").is_none(),
        "no switch for a folder that did not ask for one"
    );
    // A server that has no extension asking for a switch leaves no section.
    rt.update(|s, _| s.settings.extensions.rows = Some(vec![info("a", "A", false, true)]));
    rt.frame(FRAME);
    assert!(rt.find("settings/Extensions").is_none());
}

#[test]
fn a_flavour_picked_in_the_dialog_is_on_every_view_at_once_and_kept_for_the_next_run() {
    let prefs = file("flavour");
    let mut state = State::with(Prefs::at(&prefs));
    scenes::sample(&mut state);
    let mut rt = window(state);
    rt.click("settings");
    rt.frame(FRAME);
    rt.click("settings-appearance");
    rt.frame(FRAME);
    assert_eq!(rt.state.theme.flavour, Flavour::Mocha);
    // The keyboard starts on the flavour in force, as web's dialog focuses its checked radio.
    rt.settle_all();
    assert!(
        rt.elements()
            .into_iter()
            .any(|e| e.focused && e.path.contains("flavour%2Fmocha")),
        "the checked flavour has the keyboard"
    );

    // The strict memo check of the window fails this frame if a kept subtree still holds the last flavour.
    rt.click("flavour/latte");
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(rt.state.theme.flavour, Flavour::Latte);
    assert_eq!(
        rt.state.theme.canvas,
        crate::theme::Theme::new(Flavour::Latte).canvas
    );
    rt.state.prefs.flush();
    assert_eq!(Prefs::at(&prefs).flavour(), Flavour::Latte);

    rt.click("flavour/frappe");
    rt.frame(FRAME);
    assert_eq!(rt.state.theme.flavour, Flavour::Frappe);
    // Picking the one in force again changes nothing.
    rt.click("flavour/frappe");
    rt.frame(FRAME);
    assert_eq!(rt.state.theme.flavour, Flavour::Frappe);
    // The pick queued a write: the writer thread must be done with the folder before it goes.
    rt.state.prefs.flush();
    std::fs::remove_dir_all(prefs.parent().unwrap()).unwrap();
}

#[test]
fn the_width_and_the_diff_layout_are_kept_and_the_open_diffs_follow_them() {
    let prefs = file("width");
    let mut s = State::with(Prefs::at(&prefs));
    assert_eq!(
        (s.width, s.diff_layout),
        (Width::Comfortable, DiffLayout::Unified)
    );
    s.viewport = (1400.0, 600.0);
    crate::ui::diff::prepare(&mut s, 7, "-1 old\n+1 new", Some("a.rs"));
    assert_eq!(s.diffs[&7].mode(), rune_kit::diff::DiffMode::Unified);

    appearance::set_diff_layout(&mut s, DiffLayout::Split);
    assert_eq!(s.diff_layout, DiffLayout::Split);
    assert_eq!(s.diffs[&7].mode(), rune_kit::diff::DiffMode::Split);
    appearance::set_width(&mut s, Width::Wide);
    assert_eq!(s.width, Width::Wide);
    s.prefs.flush();

    let again = Prefs::at(&prefs);
    assert_eq!(
        (again.width(), again.diff_layout()),
        (Width::Wide, DiffLayout::Split)
    );
    std::fs::remove_dir_all(prefs.parent().unwrap()).unwrap();
}

#[test]
fn a_wider_width_gives_the_composer_more_room() {
    let left = |width| {
        let mut state = State::with(Prefs::memory());
        scenes::sample(&mut state);
        state.width = width;
        // Wide enough that the column is wider than all three choices.
        let rt = sized(state, (2000.0, 900.0));
        rt.find("model-chip").expect("the composer is on screen").0
    };
    assert!(left(Width::Comfortable) > left(Width::Wide));
    assert!(left(Width::Wide) > left(Width::Full));
}

#[test]
fn a_switch_moves_at_once_asks_the_server_with_the_new_state_and_takes_its_answer() {
    let (url, requests) = stub::routed(&[
        (
            "PUT /api/extensions/cost-meter",
            200,
            r#"{"name":"cost-meter","title":"Cost meter","description":"d","toggle":true,"enabled":true,"installed":true}"#,
        ),
        ("GET /api/extensions", 200, r#"{"extensions":[]}"#),
    ]);
    let mut s = State::with(Prefs::memory());
    s.servers = Servers::new(&url, None);
    with_rows(&mut s);

    extensions::toggle(&mut s, "cost-meter", true);
    assert!(
        row(&s, "cost-meter").enabled,
        "the switch moved before the server answered"
    );
    let request = stub::next(&requests);
    assert_eq!(request.line, "PUT /api/extensions/cost-meter HTTP/1.1");
    assert_eq!(request.json(), serde_json::json!({ "enabled": true }));

    // The answer is the folder as the server has it now: installed, which the switch alone did not say.
    until(&mut s, |s| row(s, "cost-meter").installed);
    assert!(row(&s, "cost-meter").enabled && s.settings.extensions.failure.is_none());
    // As web's `refreshExtensions`: the list is read again once the change is made.
    assert_eq!(stub::next(&requests).line, "GET /api/extensions HTTP/1.1");
}

#[test]
fn a_switch_the_server_refuses_goes_back_with_the_servers_words_on_its_row_or_in_a_toast() {
    let (url, _) = stub::answering(404, r#"{"error":"no such extension"}"#);
    for dialog_open in [false, true] {
        let mut s = State::with(Prefs::memory());
        s.servers = Servers::new(&url, None);
        with_rows(&mut s);
        s.settings.finder = dialog_open.then(rune::TextEdit::default);

        extensions::toggle(&mut s, "auto-title", false);
        assert!(!row(&s, "auto-title").enabled);
        until(&mut s, |s| s.settings.extensions.failure.is_some());
        assert!(row(&s, "auto-title").enabled, "the switch went back");
        assert_eq!(
            s.settings.extensions.failure,
            Some(("auto-title".to_owned(), "no such extension".to_owned()))
        );
        // The dialog shows it on the row; the sheet's switch has no room, so it is said as a toast.
        assert_eq!(
            s.notice.as_ref().map(|notice| notice.said()),
            (!dialog_open).then_some((Tone::Error, "Auto titles: no such extension"))
        );
    }
}

#[test]
fn a_list_read_while_a_change_is_on_its_way_does_not_move_the_switch_back() {
    let mut s = State::with(Prefs::memory());
    with_rows(&mut s);
    s.servers = Servers::new("http://127.0.0.1:9", None);
    extensions::toggle(&mut s, "cost-meter", true);
    let older = vec![info("cost-meter", "Cost meter", true, false)];
    assert!(!extensions::loaded(&mut s, Ok(older)));
    assert!(row(&s, "cost-meter").enabled);
}

#[test]
fn the_search_ranks_a_title_above_a_description_and_keeps_the_servers_order_when_nothing_is_typed()
{
    let rows = vec![
        ExtensionInfo {
            description: "Shows the git branch.".to_owned(),
            ..info("a", "Status bar", true, true)
        },
        info("b", "Git status", true, true),
        info("c", "Cost", true, true),
    ];
    let names = |query| {
        extensions_dialog::search(&rows, query)
            .iter()
            .map(|found| found.row.name.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(names(""), ["a", "b", "c"]);
    assert_eq!(names("git"), ["b", "a"]);
    assert!(names("zzz").is_empty());
    let found = extensions_dialog::search(&rows, "git");
    assert_eq!(found[0].title, [(0, 3)]);
}

#[test]
fn a_restart_says_what_web_says_and_a_server_nothing_supervises_answers_409() {
    let say = |status, reply| {
        let (url, requests) = stub::answering(status, reply);
        let mut s = State::with(Prefs::memory());
        s.servers = Servers::new(&url, None);
        server::restart(&mut s);
        assert_eq!(stub::next(&requests).line, "POST /api/restart HTTP/1.1");
        until(&mut s, |s| s.notice.is_some());
        let (tone, said) = s.notice.as_ref().unwrap().said();
        (tone, said.to_owned())
    };
    assert_eq!(
        say(200, r#"{"ok":true}"#),
        (
            Tone::Info,
            "Restarting. Running work continues after the restart.".to_owned()
        )
    );
    assert_eq!(
        say(
            409,
            r#"{"error":"start it with pnpm serve or pnpm start to restart it from the app"}"#
        ),
        (
            Tone::Error,
            "Could not restart. Start the app with pnpm dev or pnpm start.".to_owned()
        )
    );
}

#[test]
fn an_address_is_an_http_or_https_url_with_a_host_and_an_empty_remote_is_none() {
    assert_eq!(
        parse(" http://127.0.0.1:8788/ "),
        Ok("http://127.0.0.1:8788".to_owned())
    );
    assert_eq!(
        parse("https://studio.tail1.ts.net:8443"),
        Ok("https://studio.tail1.ts.net:8443".to_owned())
    );
    for bad in [
        "",
        "studio:8443",
        "ftp://studio",
        "http://",
        "http://a b",
        "http://studio/?token=1",
        "localhost",
    ] {
        assert!(parse(bad).is_err(), "{bad:?}");
    }

    let mut s = State::with(Prefs::memory());
    server::shown(&mut s, true, true);
    scenes::settings(&mut s);
    server::typed_for_scene(&mut s, "http://a:1", "");
    let held = &s.settings.addresses;
    assert_eq!(server::typed(held), Ok(("http://a:1".to_owned(), None)));
    server::typed_for_scene(&mut s, "", "");
    assert_eq!(
        server::typed(&s.settings.addresses),
        Err("Local needs an address.".to_owned())
    );
    server::typed_for_scene(&mut s, "http://a:1", "nope");
    assert_eq!(
        server::typed(&s.settings.addresses),
        Err("Remote: Enter an http:// or https:// address.".to_owned())
    );
}

#[test]
fn a_refused_address_is_not_saved_and_says_why_in_the_sheet() {
    let prefs = file("refused");
    let mut state = State::with(Prefs::at(&prefs));
    scenes::sample(&mut state);
    let before = state.servers.local().to_owned();
    let mut rt = window(state);
    rt.click("settings");
    rt.frame(FRAME);
    rt.update(|s, _| server::typed_for_scene(s, "ftp://nowhere", ""));
    rt.frame(FRAME);
    rt.click("server-save");
    rt.frame(FRAME);

    assert_eq!(rt.state.servers.local(), before);
    assert!(rt.state.settings.addresses.error.as_deref().is_some());
    rt.state.prefs.flush();
    assert_eq!(Prefs::at(&prefs).local_url(), None);
    std::fs::remove_dir_all(prefs.parent().unwrap()).unwrap();
}

/// A server that answers every request with `{}` and closes: a stream on it ends at once and opens again.
fn counting() -> (String, std::sync::mpsc::Receiver<stub::Request>) {
    stub::routed(&[
        ("GET /api/extensions", 200, r#"{"extensions":[]}"#),
        ("", 200, "{}"),
    ])
}

/// The request lines that reached the server until `wait` has passed.
fn reached(requests: &std::sync::mpsc::Receiver<stub::Request>, wait: Duration) -> Vec<String> {
    let end = Instant::now() + wait;
    let mut lines = Vec::new();
    while let Some(left) = end.checked_duration_since(Instant::now()) {
        if let Ok(request) = requests.recv_timeout(left) {
            lines.push(request.line);
        }
    }
    lines
}

fn count(lines: &[String], path: &str) -> usize {
    lines.iter().filter(|line| line.contains(path)).count()
}

#[test]
fn saving_the_addresses_picks_the_server_again_and_moves_both_streams_without_leaving_one_behind() {
    let prefs = file("save");
    let (old, old_requests) = counting();
    let (new, new_requests) = counting();
    let mut s = State::with(Prefs::at(&prefs));
    s.waker = Some(Arc::new(|| {}));
    s.servers = Servers::new(&old, None);
    stream::follow_list(&mut s);
    stream::open(&mut s, 7);
    let (old_list, old_session) = (s.list_stream.clone().unwrap(), s.stream.clone().unwrap());
    let first = reached(&old_requests, Duration::from_millis(500));
    assert!(count(&first, "/api/sessions/events") >= 1);

    server::opened(&mut s);
    server::typed_for_scene(&mut s, &format!("{new}/"), "");
    server::save(&mut s);
    // A second Save while the first is being made does nothing.
    server::save(&mut s);
    assert!(s.settings.addresses.saving);
    until(&mut s, |s| !s.settings.addresses.saving);

    assert_eq!(
        s.servers.local(),
        new,
        "the address is the one typed, without its slash"
    );
    assert_eq!(
        s.servers.chosen().as_deref(),
        Some(new.as_str()),
        "the server was picked again"
    );
    assert!(
        old_list.load(std::sync::atomic::Ordering::Relaxed)
            && old_session.load(std::sync::atomic::Ordering::Relaxed),
        "the old streams were told to stop"
    );
    let (list, session) = (s.list_stream.clone().unwrap(), s.stream.clone().unwrap());
    assert!(!list.load(std::sync::atomic::Ordering::Relaxed) && !Arc::ptr_eq(&list, &old_list));
    assert!(
        !session.load(std::sync::atomic::Ordering::Relaxed) && !Arc::ptr_eq(&session, &old_session)
    );

    // Both streams are on the new server, once each; a stream left on the old one would go on asking it. The
    // list of extensions is read again from the new one.
    while old_requests.try_recv().is_ok() {}
    let lines = reached(&new_requests, Duration::from_millis(2200));
    for path in ["GET /api/sessions/events", "GET /api/events?session=7"] {
        let asked = count(&lines, path);
        assert!((1..=3).contains(&asked), "{asked} requests of {path}");
    }
    assert!(count(&lines, "GET /api/extensions") >= 1, "{lines:?}");
    assert_eq!(
        count(&reached(&old_requests, Duration::from_millis(100)), "/api/"),
        0,
        "the old server is not asked again"
    );
    s.prefs.flush();
    assert_eq!(Prefs::at(&prefs).local_url().as_deref(), Some(new.as_str()));
    assert_eq!(
        Prefs::at(&prefs).remote_url(),
        None,
        "the remote was left as it was, so it is not a saved override"
    );
    stream::stop(&mut s);
    std::fs::remove_dir_all(prefs.parent().unwrap()).unwrap();
}

#[test]
fn save_keeps_only_the_address_that_was_changed() {
    for (typed_local, typed_remote, local, remote) in [
        // Only the remote edited: the local stays the built-in, which may change under it.
        (
            "http://127.0.0.1:8788",
            "https://b.example",
            None,
            Some("https://b.example"),
        ),
        // Only the local edited.
        (
            "http://127.0.0.1:9999",
            "https://a.example",
            Some("http://127.0.0.1:9999"),
            None,
        ),
        // The remote cleared: that is a change, saved as none.
        ("http://127.0.0.1:8788", "", None, Some("")),
    ] {
        let prefs = file("changed");
        let mut s = State::with(Prefs::at(&prefs));
        s.servers = Servers::new("http://127.0.0.1:8788", Some("https://a.example"));
        server::opened(&mut s);
        server::typed_for_scene(&mut s, typed_local, typed_remote);
        server::save(&mut s);
        until(&mut s, |s| !s.settings.addresses.saving);
        s.prefs.flush();
        let kept = Prefs::at(&prefs);
        assert_eq!(
            (kept.local_url().as_deref(), kept.remote_url().as_deref()),
            (local, remote),
            "{typed_local} {typed_remote}"
        );
        std::fs::remove_dir_all(prefs.parent().unwrap()).unwrap();
    }
}

#[test]
fn escape_closes_a_dialog_before_the_sheet_under_it() {
    let mut state = State::with(Prefs::memory());
    scenes::sample(&mut state);
    let mut rt = window(state);
    rt.click("settings");
    rt.frame(FRAME);
    rt.state.settings.extensions.rows = Some(Vec::new());
    rt.click("settings-extensions");
    rt.frame(FRAME);
    assert!(rt.state.settings.finder.is_some());
    rt.settle_all();
    assert!(
        rt.elements()
            .into_iter()
            .any(|e| e.focused && e.path.contains("ext-search")),
        "the keyboard starts in the search"
    );
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    rt.frame(FRAME);
    assert!(rt.state.settings.finder.is_none() && rt.state.shell.settings);
}
