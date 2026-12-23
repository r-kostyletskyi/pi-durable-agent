use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use rune::{Env, Runtime, Tx};

use crate::api::Servers;
use crate::prefs::Prefs;
use crate::protocol::ServerEvent;
use crate::stream::{answers, land};
use crate::{State, shell};

const WINDOW: (f32, f32) = (700.0, 700.0);

/// `count` turns, a message and a short answer each, the first message having id `first`.
fn turns(first: u64, count: u64) -> String {
    (0..count)
        .map(|at| {
            let id = first + at * 2;
            format!(
                r#"{{"id":{id},"kind":"user","text":"question {id}"}},
                   {{"id":{},"kind":"assistant","blocks":[{{"type":"text","text":"answer {id}\n\nand a second paragraph"}}]}}"#,
                id + 1
            )
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn hello(entries: &str, more: bool) -> ServerEvent {
    serde_json::from_str(&format!(
        r#"{{"type":"hello","session":1,"more":{more},"model":"m","live":{{"busy":false}},"entries":[{entries}]}}"#
    ))
    .unwrap()
}

fn entries(entries: &str) -> ServerEvent {
    serde_json::from_str(&format!(r#"{{"type":"entries","entries":[{entries}]}}"#)).unwrap()
}

fn runtime(event: ServerEvent) -> Runtime<State> {
    runtime_sized(event, WINDOW)
}

fn runtime_sized(event: ServerEvent, window: (f32, f32)) -> Runtime<State> {
    let mut state = State::with(Prefs::memory());
    state.current = Some(1);
    *state.rows.edit() = serde_json::from_str(
        r#"[{"id":1,"title":"t","busy":false,"archived":false,"activeAt":1,"unseen":false}]"#,
    )
    .unwrap();
    state.conversation.apply(event);
    let mut rt = Runtime::new(
        state,
        shell::view,
        window,
        Env {
            system_dark: true,
            scale: 1.0,
        },
    );
    // What the real app turns on in `RUNE_STRICT_KEYS` and `RUNE_VERIFY_MEMO` runs, always: a duplicate
    // key or a stale memo fails the test.
    rt.set_strict_keys(true);
    rt.verify_memos(rune::memo::MemoVerifyMode::STRICT);
    settle(&mut rt);
    rt
}

/// The reader turns the wheel: positive `points` scrolls up, negative down.
fn wheel(rt: &mut Runtime<State>, points: f32) {
    for _ in 0..((points.abs() / 300.0).ceil() as usize) {
        rt.wheel_xy(350.0, 300.0, 0.0, points.signum() * 300.0);
        rt.frame(1.0 / 60.0);
    }
    frames(rt);
}

/// A second of frames. Not `settle_all`: that fast-forwards the viewport's follow of its bottom, which
/// a reader who scrolled away has let go of only while the frames run.
fn frames(rt: &mut Runtime<State>) {
    for _ in 0..60 {
        rt.frame(1.0 / 60.0);
    }
}

fn settle(rt: &mut Runtime<State>) {
    rt.frame(0.0);
    for _ in 0..8 {
        rt.settle_all();
        rt.frame(1.0 / 60.0);
    }
}

/// Where the turn's row shows in the window, if it is built.
fn y_of(rt: &Runtime<State>, key: &str) -> Option<f32> {
    rt.find(key).map(|(_, y)| y)
}

/// The first turn the reader sees, and where.
fn reading(rt: &Runtime<State>) -> (String, f32) {
    (1..400)
        .step_by(2)
        .map(|id| format!("t{id}"))
        .find_map(|key| {
            y_of(rt, &key)
                .filter(|y| (0.0..WINDOW.1).contains(y))
                .map(|y| (key, y))
        })
        .expect("a turn is on screen")
}

fn on_screen(rt: &Runtime<State>, key: &str) -> bool {
    y_of(rt, key).is_some_and(|y| (0.0..WINDOW.1).contains(&y))
}

#[test]
fn the_list_follows_its_bottom_while_the_reader_is_there_and_lets_go_when_they_leave() {
    let mut rt = runtime(hello(&turns(1, 60), false));
    assert!(on_screen(&rt, "t119"), "a new viewport opens at the bottom");

    rt.update(|s, _| s.conversation.apply(entries(&turns(121, 1))));
    frames(&mut rt);
    assert!(
        on_screen(&rt, "t121"),
        "an entry arriving at the bottom stays in view"
    );

    wheel(&mut rt, 3000.0);
    let (turn, was) = reading(&rt);
    assert_ne!(turn, "t111", "the reader is no longer at the bottom");
    rt.update(|s, _| s.conversation.apply(entries(&turns(123, 3))));
    frames(&mut rt);
    assert_eq!(
        y_of(&rt, &turn),
        Some(was),
        "a reader who left the bottom is not pulled back to it"
    );

    wheel(&mut rt, -30000.0);
    rt.update(|s, _| s.conversation.apply(entries(&turns(129, 1))));
    frames(&mut rt);
    assert!(
        on_screen(&rt, "t129"),
        "back at the bottom, it follows again"
    );
}

#[test]
fn an_older_page_lands_above_the_reader_without_moving_what_they_read() {
    let mut rt = runtime(hello(&turns(201, 30), true));
    wheel(&mut rt, 1500.0);
    let (turn, was) = reading(&rt);
    assert_ne!(turn, "t261", "the reader is no longer at the bottom");

    rt.update(|s, tx| {
        let (before, attempt) = s
            .conversation
            .near_top(true, 0.0)
            .expect("older entries are due");
        assert_eq!(before, 201);
        let page =
            serde_json::from_str(&format!(r#"{{"entries":[{}],"more":true}}"#, turns(1, 40)))
                .unwrap();
        land(s, tx, attempt, Ok(page));
    });
    frames(&mut rt);

    let after = y_of(&rt, &turn).expect("the reader's turn is still built");
    assert!((after - was).abs() < 1.0, "{turn}: {was} became {after}");
    assert!(
        rt.state
            .conversation
            .entries
            .first()
            .is_some_and(|entry| entry.id() == 1)
    );
}

#[test]
fn a_session_with_nothing_older_has_no_room_above_its_first_turn() {
    let mut rt = runtime(hello(&turns(1, 2), true));
    assert!(rt.find("older").is_some(), "the room is the first row");

    rt.update(|s, tx| {
        let (_, attempt) = s.conversation.near_top(true, 0.0).unwrap();
        let page = serde_json::from_str(r#"{"entries":[],"more":false}"#).unwrap();
        land(s, tx, attempt, Ok(page));
    });
    settle(&mut rt);
    assert!(rt.find("older").is_none());
}

/// A server that answers every request with `body`, telling each request line to the channel.
fn serving(body: String) -> (String, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (told, asked) = channel();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let _ = told.send(line.trim().to_owned());
            while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                line.clear();
            }
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (url, asked)
}

#[test]
fn scrolling_near_the_top_fetches_the_page_above_and_prepends_it() {
    let page = format!(r#"{{"entries":[{}],"more":false}}"#, turns(1, 3));
    let (url, asked) = serving(page);
    let mut rt = runtime(hello(&turns(101, 30), true));
    // Unlike a headless run, this one has a waker: the transcript may reach for the server.
    rt.update(|s, _| {
        s.servers = Servers::new(&url, None);
        s.waker = Some(Arc::new(|| {}));
    });
    settle(&mut rt);
    assert!(asked.try_recv().is_err(), "at the bottom nothing is asked");

    wheel(&mut rt, 3000.0);

    // The server answers `/api/health` for the first pick, then the page.
    let requests: Vec<String> =
        std::iter::from_fn(|| asked.recv_timeout(Duration::from_secs(5)).ok())
            .take(2)
            .collect();
    assert!(
        requests
            .iter()
            .any(|line| line == "GET /api/history?session=1&before=101 HTTP/1.1"),
        "{requests:?}"
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while rt
        .state
        .conversation
        .entries
        .first()
        .is_some_and(|entry| entry.id() != 1)
        && Instant::now() < deadline
    {
        answers(&mut rt.state, &mut Tx::default());
        std::thread::sleep(Duration::from_millis(20));
    }
    settle(&mut rt);
    assert_eq!(rt.state.conversation.entries.len(), 66);
    assert_eq!(rt.state.conversation.older, crate::paging::Older::Exhausted);
}

#[test]
fn a_transcript_too_short_to_scroll_fetches_older_pages_until_it_fills_the_window() {
    // Every page is one turn with more above it: a window it does not fill asks for the next one.
    let page = format!(r#"{{"entries":[{}],"more":true}}"#, turns(91, 1));
    let (url, asked) = serving(page);
    // No hello yet: the session is opening, as after a pick in the sidebar.
    let mut rt = runtime_sized(entries(""), (700.0, 1400.0));
    rt.update(|s, _| {
        s.servers = Servers::new(&url, None);
        s.waker = Some(Arc::new(|| {}));
    });
    settle(&mut rt);
    // One turn under the room fits the window: nothing scrolls, so no scroll report asks.
    rt.update(|s, _| s.conversation.apply(hello(&turns(101, 1), true)));
    settle(&mut rt);

    let mut requests = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !requests
        .iter()
        .any(|line: &String| line.contains("before=91"))
        && Instant::now() < deadline
    {
        requests.extend(asked.try_iter());
        answers(&mut rt.state, &mut Tx::default());
        settle(&mut rt);
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        requests
            .iter()
            .any(|line| line == "GET /api/history?session=1&before=101 HTTP/1.1"),
        "{requests:?}"
    );
    assert!(
        requests
            .iter()
            .any(|line| line == "GET /api/history?session=1&before=91 HTTP/1.1"),
        "a page that leaves the window unfilled asks for the next: {requests:?}"
    );
}

#[test]
fn a_fold_the_reader_opens_stays_open_and_keeps_its_header_where_it_was() {
    let log = r#"{"id":1,"kind":"user","text":"go"},
        {"id":2,"kind":"assistant","blocks":[{"type":"toolCall","id":"a","name":"read","args":{"path":"a.ts"}},{"type":"text","text":"done"}]},
        {"id":3,"kind":"toolResult","callId":"a","name":"read","text":"one","isError":false}"#;
    let mut rt = runtime(hello(log, false));
    let header = y_of(&rt, "t1:a0-trigger").expect("the group's header is drawn");
    assert!(rt.find("t1:a0:0").is_none(), "folded: no steps");
    assert!(rt.find("t1:a0").is_some(), "the group itself is keyed");

    rt.click("t1:a0-trigger");
    settle(&mut rt);
    assert!(rt.state.opened.contains("t1:a0"));
    assert_eq!(y_of(&rt, "t1:a0-trigger"), Some(header));
    assert!(rt.find("t1:a0-content").is_some());
    assert!(rt.find("t1:a0:0").is_some(), "open: the step's row");

    rt.click("t1:a0-trigger");
    settle(&mut rt);
    assert!(rt.find("t1:a0-content").is_none());
}

#[test]
fn a_page_that_completes_the_turn_a_hello_cut_does_not_move_what_the_reader_sees() {
    // The hello's byte cut can land inside a turn: its first entry is an answer, and the turn is keyed
    // `t0` until the page above brings its message.
    let cut = r#"{"id":200,"kind":"assistant","blocks":[{"type":"text","text":"the end of an answer\n\nthat began above"}]}"#;
    let mut rt = runtime(hello(&format!("{cut},{}", turns(201, 30)), true));
    wheel(&mut rt, 6000.0);
    assert!(on_screen(&rt, "t0"), "the cut turn is on screen");
    let next = y_of(&rt, "t201").expect("the turn after it is built");

    rt.update(|s, tx| {
        let (_, attempt) = s
            .conversation
            .near_top(true, 0.0)
            .expect("older entries are due");
        let page = serde_json::from_str(&format!(
            r#"{{"entries":[{},{{"id":191,"kind":"user","text":"the message that began it"}}],"more":true}}"#,
            turns(101, 30)
        ))
        .unwrap();
        land(s, tx, attempt, Ok(page));
    });
    frames(&mut rt);

    assert!(rt.find("t0").is_none(), "the turn has its message now");
    let after = y_of(&rt, "t201").expect("the turn after it is still built");
    assert!(
        (after - next).abs() < 1.0,
        "the next turn moved from {next} to {after}"
    );
}

const EDIT_LOG: &str = r#"{"id":1,"kind":"user","text":"go"},
    {"id":2,"kind":"assistant","blocks":[
        {"type":"toolCall","id":"a","name":"edit","args":{"path":"a.ts","edits":[{"oldText":"x","newText":"y"}]}},
        {"type":"toolCall","id":"b","name":"read","args":{"path":"a.ts"}}]},
    {"id":3,"kind":"toolResult","callId":"a","name":"edit","text":"ok","isError":false,
        "diff":"-1 const x = 1;\n+1 const y = 1;\n 2 export {};"},
    {"id":4,"kind":"toolResult","callId":"b","name":"read","text":"const y = 1;\nexport {};","isError":false}"#;

#[test]
fn opening_an_edit_makes_its_card_and_draws_its_lines() {
    let mut rt = runtime(hello(EDIT_LOG, false));
    rt.click("t1:a0-trigger");
    settle(&mut rt);
    assert!(
        rt.state.diffs.is_empty(),
        "no card is made for a step nobody opened"
    );

    rt.click("t1:a0:0-trigger");
    settle(&mut rt);
    assert!(rt.state.diffs.contains_key(&3), "keyed by the result entry");
    assert!(rt.find("t1:a0:0/lines").is_some(), "the lines are drawn");

    // A card is the session's: another one starts without it.
    crate::stream::open(&mut rt.state, 2);
    assert!(rt.state.diffs.is_empty() && rt.state.opened.is_empty());
}

#[test]
fn a_file_a_tool_read_has_a_copy_button_that_shows_its_check_until_it_is_due_to_go() {
    let mut rt = runtime(hello(EDIT_LOG, false));
    rt.click("t1:a0-trigger");
    rt.click("t1:a0:1-trigger");
    settle(&mut rt);
    assert!(
        rt.find("t1:a0:1/copy").is_some(),
        "the file's block has its copy button"
    );

    rt.click("t1:a0:1/copy");
    settle(&mut rt);
    let copied = rt.state.copied.as_ref().expect("a copy was made");
    assert_eq!(copied.id, "t1:a0:1/copy");
    assert!(copied.until > 0.0);

    // Before it is due the check stays; once due it goes, and the view is told.
    rt.state.copied.as_mut().unwrap().until = 1e9;
    assert!(!crate::poll(&mut rt.state, 0.0, &mut Tx::default()));
    assert!(rt.state.copied.is_some());
    rt.state.copied.as_mut().unwrap().until = -1.0;
    assert!(crate::poll(&mut rt.state, 0.0, &mut Tx::default()));
    assert!(rt.state.copied.is_none());
}

#[test]
fn a_link_in_an_answer_opens_in_the_browser() {
    let log = r#"{"id":1,"kind":"user","text":"go"},
        {"id":2,"kind":"assistant","blocks":[{"type":"text","text":"Read [the docs](https://example.com/docs)."}]}"#;
    let mut rt = runtime(hello(log, false));
    let (x, y) = rt
        .find("https://example.com/docs")
        .expect("the link is drawn");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(&mut rt);
    assert_eq!(rt.take_url_requests(), ["https://example.com/docs"]);
}

#[test]
fn words_selected_in_an_answer_are_offered_and_quoting_them_goes_to_the_composer() {
    let log = r#"{"id":1,"kind":"user","text":"go"},
        {"id":2,"kind":"assistant","blocks":[{"type":"text","text":"Which of these should I keep? Some more words here."}]}"#;
    let mut rt = runtime(hello(log, false));
    let (x, y) = rt.find("t1:r0").unwrap();
    rt.pointer_move(x - 100.0, y);
    rt.pointer_down(x - 100.0, y);
    rt.frame(0.02);
    for step in 1..=10 {
        rt.pointer_move(x - 100.0 + step as f32 * 10.0, y);
        rt.frame(0.02);
    }
    rt.pointer_up(x, y);
    settle(&mut rt);
    let picked = rt.state.picked.as_ref().expect("the selection is offered");
    assert_eq!(picked.text, "me more word");
    assert!(
        rt.find("quote").is_some(),
        "the Quote button follows the words"
    );

    rt.click("quote");
    settle(&mut rt);
    assert_eq!(rt.state.quotes.of(1), ["me more word"]);
    assert!(rt.state.picked.is_none());
    assert!(rt.find("quote").is_none());
    assert_eq!(
        rt.presented_focus_key(),
        Some("draft"),
        "the caret is ready for the question"
    );
}

#[test]
fn a_picture_opens_in_the_viewer_which_steps_between_pictures_and_closes() {
    let log = r#"{"id":1,"kind":"user","text":"look","files":[
            {"name":"a.png","path":"/u/a.png","size":10,"image":true},
            {"name":"b.png","path":"/u/b.png","size":10,"image":true}]}"#;
    let mut rt = runtime(hello(log, false));
    rt.update(|s, _| {
        for path in ["/u/a.png", "/u/b.png"] {
            let source = crate::images::Source::Upload { path: path.into() };
            for size in [crate::images::Size::Thumb, crate::images::Size::Full] {
                s.images
                    .seed(source.clone(), size, 8, 4, vec![128; 8 * 4 * 4]);
            }
        }
    });
    settle(&mut rt);

    rt.click("t1/user/file//u/b.png");
    settle(&mut rt);
    let open = rt.state.lightbox.as_ref().expect("the picture opened");
    assert_eq!(
        (open.shots.len(), open.index),
        (2, 1),
        "it opened on the one that was pressed"
    );
    assert!(rt.find("lightbox-previous").is_some());

    rt.click("lightbox-previous");
    assert_eq!(rt.state.lightbox.as_ref().map(|open| open.index), Some(0));
    rt.click("lightbox-previous");
    assert_eq!(
        rt.state.lightbox.as_ref().map(|open| open.index),
        Some(0),
        "no wrapping"
    );
    rt.click("lightbox-next");
    assert_eq!(rt.state.lightbox.as_ref().map(|open| open.index), Some(1));

    rt.click(rune_kit::image_zoom::CLOSE_KEY);
    assert!(rt.state.lightbox.is_none());
}

#[test]
fn an_edit_opened_before_its_result_comes_gets_its_card_when_the_result_arrives() {
    let waiting = r#"{"id":1,"kind":"user","text":"go"},
        {"id":2,"kind":"assistant","blocks":[{"type":"toolCall","id":"a","name":"edit","args":{"path":"a.ts"}}]}"#;
    let mut state = hello(waiting, false);
    let mut rt = runtime({
        // The run is still going: the call may yet get its result.
        if let ServerEvent::Hello { live, .. } = &mut state {
            live.busy = true;
        }
        state
    });
    rt.click("t1:a0-trigger");
    rt.click("t1:a0:0-trigger");
    settle(&mut rt);
    assert!(rt.state.diffs.is_empty());
    assert!(
        rt.state.awaiting.contains_key("a"),
        "the step waits for its result"
    );

    rt.update(|s, _| {
        s.conversation.apply(entries(
            r#"{"id":3,"kind":"toolResult","callId":"a","name":"edit","text":"ok","isError":false,
                "diff":"-1 old\n+1 new"}"#,
        ));
        assert!(crate::ui::diff::arrived(s));
    });
    settle(&mut rt);
    assert!(rt.state.awaiting.is_empty());
    assert!(rt.find("t1:a0:0/lines").is_some(), "the card is drawn");
}

#[test]
fn a_code_block_in_an_answer_shows_its_check_after_its_copy_button_is_pressed() {
    let log = r#"{"id":1,"kind":"user","text":"go"},
        {"id":2,"kind":"assistant","blocks":[{"type":"text","text":"Try:\n\n```ts\nconst a = 1;\n```"}]}"#;
    let mut rt = runtime(hello(log, false));
    rt.click("t1:r0/code-0/copy");
    settle(&mut rt);
    let copied = rt.state.copied.as_ref().expect("a copy was made");
    assert_eq!(copied.id, "t1:r0/code-0/copy");
    // The block drew its check: its button is labelled as copied.
    let copy = rt.find_by_role("button", "Copied");
    assert!(copy.is_ok(), "the answer's button shows the check");
}

#[test]
fn a_failed_attempt_waiting_to_be_retried_shows_after_the_last_turn_until_the_next_one_starts() {
    let live = |live: &str| -> ServerEvent {
        serde_json::from_str(&format!(r#"{{"type":"live","session":1,"live":{live}}}"#)).unwrap()
    };
    let mut rt = runtime(hello(&turns(1, 1), false));
    assert!(rt.find("retry").is_none());

    rt.update(|s, _| {
        s.conversation.apply(live(
            r#"{"busy":true,"retry":{"at":9999999999999,"error":"429 overloaded"}}"#,
        ));
    });
    settle(&mut rt);
    let (_, below) = rt.find("retry").expect("the mark shows");
    assert!(below > y_of(&rt, "t1").unwrap(), "after the last turn");

    rt.update(|s, _| s.conversation.apply(live(r#"{"busy":true}"#)));
    settle(&mut rt);
    assert!(
        rt.find("retry").is_none(),
        "the next attempt took its place"
    );
}
