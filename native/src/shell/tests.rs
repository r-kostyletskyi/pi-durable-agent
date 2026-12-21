use rune::{Env, Key, KeyEvent, Mods, Runtime, TouchPhase, Tx};

use super::*;
use crate::composer::notice::Tone;
use crate::prefs::Prefs;
use crate::protocol::{self, ExtensionNotice, NoticeLevel};
use crate::scenes;
use crate::stream::{Frame, answers};

fn runtime(state: State, size: (f32, f32)) -> Runtime<State> {
    let mut rt = Runtime::new(
        state,
        view,
        size,
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    rt.frame(0.0);
    rt
}

fn sample(size: (f32, f32)) -> Runtime<State> {
    let mut state = State::with(Prefs::memory());
    scenes::sample(&mut state);
    runtime(state, size)
}

const PHONE: (f32, f32) = (390.0, 844.0);
const DESKTOP: (f32, f32) = (1100.0, 720.0);
const FRAME: f64 = 1.0 / 60.0;

fn press(rt: &mut Runtime<State>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    rt.frame(FRAME);
}

/// A prefs file of its own in a folder of its own, which a test reads back to see what was kept.
fn file(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("pi-durable-shell-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("prefs.json")
}

#[test]
fn on_a_phone_the_drawer_opens_and_a_tapped_session_opens_and_closes_it() {
    let mut rt = sample(PHONE);

    rt.click("open-drawer");
    rt.frame(FRAME);
    assert!(rt.state.shell.drawer.is_open());

    rt.click("row/2/open");
    rt.frame(FRAME);
    assert_eq!(rt.state.current, Some(2));
    assert!(!rt.state.shell.drawer.is_open());
}

#[test]
fn a_wide_window_keeps_the_list_beside_the_conversation() {
    let mut rt = sample(DESKTOP);

    assert!(rt.find("open-drawer").is_none());
    assert!(rt.find("close-drawer").is_none());
    rt.click("row/3/open");
    rt.frame(FRAME);
    assert_eq!(rt.state.current, Some(3));
}

#[test]
fn escape_closes_the_drawer_and_the_settings_sheet() {
    let mut rt = sample(PHONE);
    rt.click("open-drawer");
    rt.frame(FRAME);
    assert!(rt.state.shell.drawer.is_open());
    press(&mut rt, Key::Escape);
    assert!(!rt.state.shell.drawer.is_open());

    rt.click("settings");
    rt.frame(FRAME);
    assert!(rt.state.shell.settings);
    assert!(rt.find("settings-sheet").is_some());
    press(&mut rt, Key::Escape);
    assert!(!rt.state.shell.settings);
}

#[test]
fn a_swipe_from_the_left_edge_opens_the_drawer_on_a_phone_and_nothing_else_does() {
    let swipe = |from: (f32, f32), to: (f32, f32)| {
        let mut rt = sample(PHONE);
        rt.touch(1, TouchPhase::Started, from.0, from.1, 0.0);
        for step in 1..=6 {
            let at = step as f32 / 6.0;
            let (x, y) = (from.0 + (to.0 - from.0) * at, from.1 + (to.1 - from.1) * at);
            rt.touch(1, TouchPhase::Moved, x, y, f64::from(step) * 0.02);
        }
        rt.touch(1, TouchPhase::Ended, to.0, to.1, 0.14);
        rt.frame(FRAME);
        rt.state.shell.drawer.is_open()
    };
    assert!(
        swipe((6.0, 400.0), (90.0, 410.0)),
        "far enough from the edge"
    );
    assert!(!swipe((6.0, 400.0), (40.0, 400.0)), "not far enough");
    assert!(!swipe((100.0, 400.0), (200.0, 400.0)), "not from the edge");
    assert!(
        !swipe((6.0, 400.0), (30.0, 520.0)),
        "mostly down, not across"
    );

    // Down first, then across: given up at the turn, so the long way across later does not open it.
    let mut rt = sample(PHONE);
    for (step, (x, y)) in [(6.0, 400.0), (14.0, 470.0), (60.0, 480.0), (100.0, 480.0)]
        .into_iter()
        .enumerate()
    {
        let phase = if step == 0 {
            TouchPhase::Started
        } else {
            TouchPhase::Moved
        };
        rt.touch(1, phase, x, y, step as f64 * 0.03);
    }
    rt.touch(1, TouchPhase::Ended, 100.0, 480.0, 0.15);
    rt.frame(FRAME);
    assert!(!rt.state.shell.drawer.is_open());
}

/// A finger at `x`, moving 20 points every 0.05 s: slower than a flick, so where it lets go decides.
fn drag_to(rt: &mut Runtime<State>, path: &[f32], y: f32) {
    for (step, &x) in path.iter().enumerate() {
        let phase = if step == 0 {
            TouchPhase::Started
        } else {
            TouchPhase::Moved
        };
        rt.touch(1, phase, x, y, step as f64 * 0.05);
        rt.frame(FRAME);
    }
}

#[test]
fn the_drawer_follows_the_finger_and_settles_where_it_lets_go() {
    let across: Vec<f32> = (0..=10).map(|step| 6.0 + 20.0 * step as f32).collect();

    let mut rt = sample(PHONE);
    drag_to(&mut rt, &across[..6], 400.0);
    let (x, _) = rt.find("drawer").expect("mounted under the finger");
    // A whole-window panel whose right edge is about where the finger is: its centre half a window left of it.
    assert!((x - (106.0 - PHONE.0 / 2.0)).abs() < 12.0, "centre at {x}");
    drag_to(&mut rt, &across, 400.0);
    rt.touch(1, TouchPhase::Ended, 206.0, 400.0, 0.55);
    rt.frame(FRAME);
    assert!(
        rt.state.shell.drawer.is_open(),
        "let go past a third of the way"
    );

    // Brought back toward the edge before letting go: it goes back.
    let mut rt = sample(PHONE);
    let there_and_back: Vec<f32> = across.iter().chain(across.iter().rev()).copied().collect();
    drag_to(&mut rt, &there_and_back, 400.0);
    rt.touch(1, TouchPhase::Ended, 6.0, 400.0, 1.05);
    rt.frame(FRAME);
    assert!(!rt.state.shell.drawer.is_open());

    // Open, a finger pushes it back out to the left.
    let mut rt = sample(PHONE);
    rt.click("open-drawer");
    rt.frame(1.0);
    let back: Vec<f32> = across.iter().rev().map(|x| x + 120.0).collect();
    drag_to(&mut rt, &back, 600.0);
    rt.touch(1, TouchPhase::Ended, 126.0, 600.0, 0.55);
    rt.frame(FRAME);
    assert!(!rt.state.shell.drawer.is_open());
}

#[test]
fn the_sidebar_is_dragged_wider_within_its_bounds_and_the_width_is_kept_for_the_next_run() {
    let prefs = file("width");
    let mut state = State::with(Prefs::at(&prefs));
    scenes::sample(&mut state);
    let mut rt = runtime(state, DESKTOP);
    assert_eq!(rt.state.shell.sidebar.width(), 264.0);

    let (x, y) = rt.find("sidebar-grip").expect("the grip is on the edge");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(0.02);
    for step in 1..=10 {
        rt.pointer_move(x + step as f32 * 10.0, y);
        rt.frame(0.02);
    }
    rt.pointer_up(x + 100.0, y);
    rt.frame(0.02);
    assert_eq!(rt.state.shell.sidebar.width(), 364.0);

    // Past what a 1100-point window allows (40%), it stops.
    let (x, y) = rt.find("sidebar-grip").unwrap();
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(0.02);
    for step in 1..=10 {
        rt.pointer_move(x + step as f32 * 20.0, y);
        rt.frame(0.02);
    }
    rt.pointer_up(x + 200.0, y);
    rt.frame(0.02);
    assert_eq!(rt.state.shell.sidebar.width(), 440.0);

    rt.state.prefs.flush();
    assert_eq!(Prefs::at(&prefs).sidebar_width(), Some(440.0));
    assert_eq!(Shell::new(&Prefs::at(&prefs)).sidebar.width(), 440.0);
    std::fs::remove_dir_all(prefs.parent().unwrap()).unwrap();
}

#[test]
fn the_arrow_keys_step_the_sidebar_by_16_and_the_grip_is_a_tab_stop() {
    let mut rt = sample(DESKTOP);
    rt.click("sidebar-grip");
    rt.frame(FRAME);
    assert_eq!(rt.presented_focus_key(), Some("sidebar-grip"));
    press(&mut rt, Key::Right);
    assert_eq!(rt.state.shell.sidebar.width(), 280.0);
    press(&mut rt, Key::Left);
    press(&mut rt, Key::Left);
    assert_eq!(rt.state.shell.sidebar.width(), 248.0);
    // Home puts it back to the default, as a double press does.
    press(&mut rt, Key::Home);
    assert_eq!(rt.state.shell.sidebar.width(), 264.0);
}

#[test]
fn collapsing_folds_the_sidebar_to_its_rail_and_the_choice_is_kept() {
    let prefs = file("collapse");
    let mut state = State::with(Prefs::at(&prefs));
    scenes::sample(&mut state);
    let mut rt = runtime(state, DESKTOP);
    assert!(rt.find("collapse").is_some() && rt.find("expand").is_none());

    rt.click("collapse");
    rt.settle_all();
    assert!(rt.state.shell.collapsed);
    assert!(rt.find("expand").is_some());
    // The folded list stays mounted for its fade, but nothing in it takes a press or Tab.
    assert!(
        rt.elements()
            .iter()
            .filter(|e| e.key.as_deref() == Some("collapse"))
            .all(|e| e.inert)
    );
    // The conversation takes what the rail leaves, not the whole window beside it.
    let (main, _) = rt.presented("main-pane").unwrap();
    assert!(main[0] + main[2] <= DESKTOP.0 + 0.5, "{main:?}");
    rt.state.prefs.flush();
    assert!(Prefs::at(&prefs).sidebar_collapsed());
    assert!(Shell::new(&Prefs::at(&prefs)).collapsed);

    // A mark of the rail still opens its session.
    rt.click("rail/3");
    rt.frame(FRAME);
    assert_eq!(rt.state.current, Some(3));

    rt.click("expand");
    rt.settle_all();
    assert!(!rt.state.shell.collapsed);
    rt.state.prefs.flush();
    assert!(!Prefs::at(&prefs).sidebar_collapsed());
    std::fs::remove_dir_all(prefs.parent().unwrap()).unwrap();
}

#[test]
fn the_home_page_lists_every_session_and_the_home_button_gets_there_from_a_conversation() {
    let mut rt = sample(DESKTOP);
    rt.state.draft = rune::TextEdit::new("not sent yet");
    assert!(rt.find("home").is_some());
    rt.click("home");
    rt.frame(FRAME);
    assert_eq!(rt.state.current, None);
    assert!(rt.find("home-header").is_some());
    assert!(rt.find("composer").is_none());
    assert_eq!(rt.state.drafts.of(1), "not sent yet", "kept for its return");

    rt.click("home/Not viewed/2");
    rt.frame(FRAME);
    assert_eq!(rt.state.current, Some(2));
    assert_eq!(rt.state.draft.text, "");
    rt.click("home");
    rt.click("home/Working/1");
    rt.frame(FRAME);
    assert_eq!(rt.state.draft.text, "not sent yet");
}

fn notice(session: Option<u64>) -> ExtensionNotice {
    ExtensionNotice {
        level: NoticeLevel::Success,
        message: "Finished".into(),
        session,
        description: Some("14 files changed".into()),
    }
}

#[test]
fn a_notice_about_another_session_is_a_toast_that_opens_it_and_one_about_the_open_one_is_silent() {
    use alert::{Target, target};
    let mut s = State::with(Prefs::memory());
    scenes::sample(&mut s);

    assert_eq!(
        target(&notice(Some(2)), s.current),
        Target::Session {
            tone: Tone::Success,
            session: 2,
            title: "Finished".into(),
            description: Some("14 files changed".into()),
        }
    );
    assert_eq!(target(&notice(Some(1)), s.current), Target::Silent);
    assert_eq!(
        target(&notice(None), s.current),
        Target::Plain {
            tone: Tone::Success,
            message: "Finished".into()
        }
    );
    // With no session open, the same notice is the other session's too.
    assert!(matches!(
        target(&notice(Some(1)), None),
        Target::Session { session: 1, .. }
    ));

    // As frames: the list stream's, and the open session's own.
    let frame = |s: &State, notice: ExtensionNotice| {
        s.outbox
            .send(Frame::List(Ok(protocol::SessionsEvent::ExtensionNotice {
                notice,
            })))
            .unwrap();
    };
    frame(&s, notice(Some(1)));
    assert!(!answers(&mut s, &mut Tx::default()));
    assert!(s.notice.is_none(), "the open session shows it itself");

    // A notice about no session is not said from the list.
    s.connected = false;
    frame(&s, notice(None));
    assert!(
        answers(&mut s, &mut Tx::default()),
        "the first frame after a drop changes the bar's word"
    );
    assert!(s.connected && s.notice.is_none());
    frame(&s, notice(None));
    assert!(!answers(&mut s, &mut Tx::default()));

    frame(&s, notice(Some(2)));
    assert!(answers(&mut s, &mut Tx::default()));
    let said = s.notice.as_ref().unwrap();
    assert_eq!(
        (said.said(), said.opens()),
        ((Tone::Success, "Finished"), Some(2))
    );
    s.notice = None;

    let session_frame = |s: &State, id: u64, notice: ExtensionNotice| {
        s.outbox
            .send(Frame::Session(
                id,
                protocol::ServerEvent::ExtensionNotice { notice },
            ))
            .unwrap();
    };
    session_frame(&s, 1, notice(None));
    assert!(answers(&mut s, &mut Tx::default()));
    let said = s.notice.as_ref().unwrap();
    assert_eq!(
        (said.said(), said.opens()),
        ((Tone::Success, "Finished"), None)
    );
    s.notice = None;
    // A frame of a stream that is no longer the open one says nothing.
    session_frame(&s, 2, notice(None));
    assert!(!answers(&mut s, &mut Tx::default()));
    assert!(s.notice.is_none());
}

#[test]
fn pressing_a_session_toast_opens_its_session_and_takes_the_toast_away() {
    let mut state = State::with(Prefs::memory());
    scenes::alert(&mut state);
    let mut rt = runtime(state, DESKTOP);
    assert_eq!(rt.state.current, Some(1));
    rt.click("notice");
    rt.frame(FRAME);
    assert_eq!(rt.state.current, Some(2));
    assert!(rt.state.notice.is_none());
}

#[test]
fn the_composers_buttons_are_reached_by_tab_from_the_field() {
    let mut rt = sample(DESKTOP);
    // Send is dimmed, and out of the ring, while there is nothing to send.
    rt.state.draft = rune::TextEdit::new("a message");
    rt.click("draft");
    rt.frame(FRAME);
    let mut reached = Vec::new();
    for _ in 0..8 {
        press(&mut rt, Key::Tab);
        reached.extend(rt.presented_focus_key().map(str::to_owned));
    }
    for button in ["attach", "model-chip", "stop", "send", "modes"] {
        assert!(
            reached.iter().any(|key| key == button),
            "{button} is a tab stop: {reached:?}"
        );
    }
}

#[test]
fn the_status_bar_and_its_menu_name_the_sessions_at_work() {
    let mut rt = sample(DESKTOP);
    assert!(rt.find("sessions-status").is_some());
    rt.click("sessions-status");
    rt.frame(FRAME);
    assert!(rt.state.shell.working.is_open());
    // The only other session that needs a look is the unseen one; "All sessions" goes home.
    assert!(rt.find("working/2").is_some());
    rt.click("working/home");
    rt.frame(FRAME);
    assert_eq!(rt.state.current, None);
    assert!(!rt.state.shell.working.is_open());
}

#[test]
fn on_a_phone_the_session_list_is_the_whole_window_and_an_issue_stays_with_its_session() {
    let mut rt = sample(PHONE);
    rt.state.composer_error = Some("the server refused the message".into());
    rt.click("open-drawer");
    // Slid in.
    for _ in 0..20 {
        rt.frame(0.05);
    }
    let (x, y) = rt.find("sidebar").unwrap();
    assert_eq!(
        (x, y > 400.0),
        (195.0, true),
        "centred on a 390-point window: it fills it"
    );

    rt.click("row/2/open");
    rt.frame(FRAME);
    assert_eq!(rt.state.composer_error, None);
}

#[test]
fn the_collapsed_rail_has_no_grip_to_drag_or_tab_to() {
    let mut rt = sample(DESKTOP);
    assert!(rt.find("sidebar-grip").is_some());
    rt.click("collapse");
    rt.settle_all();
    assert!(rt.find("sidebar-grip").is_none());
    assert!(rt.find("expand").is_some());
}

fn texts(rt: &Runtime<State>) -> Vec<String> {
    rt.elements()
        .into_iter()
        .filter_map(|e| e.text)
        .collect::<Vec<_>>()
}

#[test]
fn home_says_the_server_did_not_answer_while_the_list_is_failing_and_not_that_there_are_no_sessions()
 {
    let mut state = State::with(Prefs::memory());
    state.status = crate::state::Status::Failed("the server did not answer".into());
    let rt = runtime(state, DESKTOP);
    let said = texts(&rt);
    assert!(
        said.iter()
            .any(|text| text == "The server did not answer. Trying again…"),
        "{said:?}"
    );
    assert!(!said.iter().any(|text| text == "No sessions yet"));

    let mut state = State::with(Prefs::memory());
    state.status = crate::state::Status::Ready;
    assert!(
        texts(&runtime(state, DESKTOP))
            .iter()
            .any(|text| text == "No sessions yet")
    );
}

fn label_of(rt: &Runtime<State>, key: &str) -> String {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("no {key}"))
        .label
        .unwrap_or_default()
}

#[test]
fn what_is_read_out_holds_what_is_seen_in_the_rows_and_the_folders() {
    let rt = sample(DESKTOP);
    let s = &rt.state;
    let seen = texts(&rt);
    // A row says its title and its age, both of which it shows.
    let row = s.rows.iter().find(|row| row.active_at.is_some()).unwrap();
    let (title, age) = (
        row.title.clone().unwrap_or_default(),
        crate::format::ago(row.active_at.unwrap(), s.now),
    );
    let name = label_of(&rt, &format!("row/{}/open", row.id));
    assert_eq!(name, format!("{title}, {age}"));
    assert!(seen.contains(&age), "{age} is on screen: {seen:?}");
    // The status bar's trigger has no label of its own: it is read out as the words it shows.
    assert_eq!(label_of(&rt, "sessions-status"), "");
    assert!(
        seen.iter()
            .any(|text| ["ready", "working", "offline"].contains(&text.as_str())),
        "{seen:?}"
    );
    // A folder says its name and how many it holds, which it shows.
    let folder = rt
        .elements()
        .into_iter()
        .find(|e| {
            e.key
                .as_deref()
                .is_some_and(|key| key.starts_with("folder/") && key.ends_with("/fold"))
        })
        .expect("a folder");
    let label = folder.label.unwrap_or_default();
    assert!(
        label
            .rsplit_once(' ')
            .is_some_and(|(_, count)| count.parse::<usize>().is_ok()),
        "{label}"
    );
}

#[test]
fn a_session_a_finger_picks_from_the_drawer_gets_the_keyboard_however_the_drawer_opened() {
    fn tap(rt: &mut Runtime<State>, key: &str, at: f64) {
        let (x, y) = rt.find(key).expect(key);
        rt.touch(9, TouchPhase::Started, x, y, at);
        rt.touch(9, TouchPhase::Ended, x, y, at + 0.05);
        rt.frame(FRAME);
    }
    for swipe in [false, true] {
        let mut rt = sample(PHONE);
        if swipe {
            rt.touch(1, TouchPhase::Started, 6.0, 400.0, 0.0);
            for step in 1..=6 {
                let x = 6.0 + 14.0 * step as f32;
                rt.touch(1, TouchPhase::Moved, x, 400.0, f64::from(step) * 0.02);
            }
            rt.touch(1, TouchPhase::Ended, 90.0, 400.0, 0.14);
            rt.frame(FRAME);
        } else {
            tap(&mut rt, "open-drawer", 0.0);
        }
        for _ in 0..30 {
            rt.frame(FRAME);
        }
        assert!(rt.state.shell.drawer.is_open(), "swipe: {swipe}");
        tap(&mut rt, "row/2/open", 1.0);
        rt.frame(FRAME);
        assert_eq!(rt.state.current, Some(2));
        assert_eq!(rt.presented_focus_key(), Some("draft"), "swipe: {swipe}");
    }
}

#[derive(Default)]
struct Pop {
    open: bool,
}

fn pop_view(s: &State, layer: &mut Vec<El>) -> Option<El> {
    use pi_durable_agent_native_sdk::{Host, popover, rune_kit::Popover};
    let open = s.store().get::<Pop>().is_some_and(|held| held.open);
    let chip = el()
        .key("pop")
        .size(20.0, 20.0)
        .on_press(|s: &mut State| s.store_mut().get_mut::<Pop>().open ^= true);
    let pop = Popover::new("pop-popover")
        .trigger(chip)
        .open(open)
        .on_close(|s: &mut State| s.store_mut().get_mut::<Pop>().open = false);
    Some(
        popover::lazy(pop, open, || el().key("pop-body").size(40.0, 40.0))
            .build(s.theme.kit(), layer),
    )
}

#[test]
fn a_press_in_the_conversation_closes_a_status_bar_popover() {
    use pi_durable_agent_native_sdk::{Half, Host, StatusItem};
    let mut state = State::with(Prefs::memory());
    scenes::sample(&mut state);
    state.halves = vec![(
        "pop",
        Half {
            status: vec![StatusItem {
                id: "pop",
                slot: "start",
                order: 0,
                view: pop_view,
            }],
            ..Half::default()
        },
    )];
    state.settings.extensions.rows = Some(vec![protocol::ExtensionInfo {
        name: "pop".to_owned(),
        title: "pop".to_owned(),
        description: String::new(),
        toggle: false,
        enabled: true,
        installed: true,
        error: None,
    }]);
    let mut rt = runtime(state, DESKTOP);
    let open = |rt: &Runtime<State>| rt.state.store().get::<Pop>().is_some_and(|held| held.open);
    rt.click("pop");
    rt.frame(FRAME);
    assert!(open(&rt));
    assert!(rt.find("transcript").is_some());
    rt.click("pop-body");
    rt.frame(FRAME);
    assert!(open(&rt));
    rt.click("transcript");
    rt.frame(FRAME);
    assert!(!open(&rt));
    // The chip's own press toggles, and is not also an outside press that closes.
    rt.click("pop");
    rt.frame(FRAME);
    rt.click("pop");
    rt.frame(FRAME);
    assert!(!open(&rt));
}
