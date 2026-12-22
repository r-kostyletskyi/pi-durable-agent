use std::time::{Duration, Instant};

use rune::{Env, Key, KeyEvent, Mods, Runtime, Tx};

use super::attachments::Source;
use super::commands::new_session;
use super::model_menu;
use super::notice::Tone;
use super::send_modes::SendMode;
use super::*;
use crate::api::Servers;
use crate::prefs::Prefs;
use crate::protocol::{ClientAttachment, ClientQueued, QueuedMode};
use crate::stream::{Frame, answers, open};
use crate::{protocol, scenes, shell, stub};

/// The sample session (a run going) with its server at `url`, and a prefs store that stays in memory.
fn state(url: &str) -> State {
    let mut s = State::with(Prefs::memory());
    scenes::sample(&mut s);
    s.servers = Servers::new(url, None);
    s
}

/// Takes the answers of background work until `done` holds.
fn until(s: &mut State, tx: &mut Tx, done: impl Fn(&State) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done(s) && Instant::now() < deadline {
        answers(s, tx);
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(done(s), "the answer did not arrive");
}

fn idle(s: &mut State) {
    let event = serde_json::from_str(r#"{"type":"live","session":1,"live":{"busy":false}}"#);
    s.outbox.send(Frame::Session(1, event.unwrap())).unwrap();
    answers(s, &mut Tx::default());
}

fn attachment(name: &str, path: &str, image: bool) -> ClientAttachment {
    ClientAttachment {
        name: name.into(),
        path: path.into(),
        size: 2048.0,
        image,
    }
}

#[test]
fn a_message_goes_out_with_its_files_and_a_mode_only_while_a_run_goes_on() {
    let (url, requests) = stub::answering(202, "{}");
    let mut s = state(&url);
    s.mode = SendMode::FollowUp;
    s.files
        .add_sent(1, &[attachment("a.png", "/uploads/a.png", true)]);
    s.draft = rune::TextEdit::new("hi");
    send(&mut s);

    let body = stub::next(&requests).json();
    assert_eq!(body["text"], "hi");
    assert_eq!(body["files"], serde_json::json!(["/uploads/a.png"]));
    assert_eq!(body["mode"], "followUp");
    assert_eq!(s.history.of(1), ["hi"], "remembered as it is sent");
    until(&mut s, &mut Tx::default(), |s| s.draft.text.is_empty());
    assert!(s.files.of(1).is_empty(), "the file went with the message");
    assert_eq!(s.mode, SendMode::FollowUp, "a queue stays chosen");

    idle(&mut s);
    s.draft = rune::TextEdit::new("and again");
    send(&mut s);
    let body = stub::next(&requests).json();
    assert!(body.get("mode").is_none(), "{body}");
}

#[test]
fn an_interrupt_is_spent_by_its_message_and_by_the_run_ending() {
    let (url, requests) = stub::answering(202, "{}");
    let mut s = state(&url);
    s.mode = SendMode::Interrupt;
    s.draft = rune::TextEdit::new("stop that");
    send(&mut s);
    assert_eq!(stub::next(&requests).json()["mode"], "interrupt");
    until(&mut s, &mut Tx::default(), |s| s.mode == SendMode::Steer);

    s.mode = SendMode::Interrupt;
    idle(&mut s);
    assert_eq!(
        s.mode,
        SendMode::Steer,
        "no run is going: nothing to interrupt"
    );
    s.mode = SendMode::FollowUp;
    idle(&mut s);
    assert_eq!(s.mode, SendMode::FollowUp);
}

#[test]
fn a_send_waits_for_files_still_going_up_and_a_failed_upload_is_not_sent() {
    let (url, requests) = stub::answering(202, "{}");
    let mut s = state(&url);
    s.files
        .add(1, "big.bin", 0, false, attachments::Upload::Uploading);
    s.draft = rune::TextEdit::new("with a file");
    send(&mut s);
    assert!(!s.sent.is_busy(), "nothing was sent");
    assert_eq!(s.draft.text, "with a file");

    s.files = attachments::Files::default();
    s.files.add(
        1,
        "bad.bin",
        0,
        false,
        attachments::Upload::Failed(attachments::Failure::Failed),
    );
    send(&mut s);
    assert_eq!(stub::next(&requests).json()["files"], serde_json::json!([]));
}

#[test]
fn a_file_uploads_off_the_ui_thread_and_lands_in_its_session_whichever_is_open() {
    let (url, requests) = stub::answering(
        201,
        r#"{"path":"/data/uploads/9-shot.png","name":"shot.png","size":3,"mime":"image/png"}"#,
    );
    let mut s = state(&url);
    let file = std::env::temp_dir().join(format!("pi-durable-composer-{}.png", std::process::id()));
    std::fs::write(&file, [7, 8, 9]).unwrap();

    attachments::attach(&mut s, 1, vec![Source::Path(file.clone())]);
    assert!(s.files.uploading(1), "it shows at once, as uploading");
    // The reader moves on to another session before the upload ends.
    s.current = Some(2);
    let request = stub::next(&requests);
    assert_eq!(request.body, [7, 8, 9]);
    assert_eq!(
        request.header("x-filename"),
        Some(file.file_name().unwrap().to_str().unwrap())
    );
    until(&mut s, &mut Tx::default(), |s| !s.files.uploading(1));
    assert_eq!(s.files.paths(1), ["/data/uploads/9-shot.png"]);
    assert!(s.files.of(2).is_empty());
    std::fs::remove_file(file).unwrap();

    // Pasted pixels have no file: they go up as bytes, named as web's clipboard names them.
    attachments::attach(
        &mut s,
        2,
        vec![Source::Bytes {
            name: "image.png".into(),
            data: vec![1, 2],
        }],
    );
    assert_eq!(stub::next(&requests).body, [1, 2]);
}

#[test]
fn a_refused_upload_says_failed_and_can_be_taken_out() {
    let (url, _) = stub::answering(413, r#"{"error":"body is too large"}"#);
    let mut s = state(&url);
    attachments::attach(
        &mut s,
        1,
        vec![Source::Bytes {
            name: "big.bin".into(),
            data: vec![0],
        }],
    );
    until(&mut s, &mut Tx::default(), |s| !s.files.uploading(1));
    assert_eq!(
        s.files.of(1)[0].upload,
        attachments::Upload::Failed(attachments::Failure::Failed)
    );
    let key = s.files.of(1)[0].key;
    s.files.remove(1, &[key]);
    assert!(s.files.of(1).is_empty());
}

fn queued(mode: QueuedMode, text: &str) -> ClientQueued {
    ClientQueued {
        id: 41,
        mode,
        text: text.into(),
        files: vec![attachment("shot.png", "/uploads/shot.png", true)],
        author: None,
    }
}

#[test]
fn a_queued_message_taken_back_to_edit_returns_with_its_mode_files_and_quotes_below_the_draft() {
    let (url, requests) = stub::answering(200, r#"{"result":"aborted"}"#);
    let mut s = state(&url);
    s.draft = rune::TextEdit::new("what I was writing");
    s.mode = SendMode::Steer;
    let item = queued(QueuedMode::FollowUp, "> quoted words\n\nand my question");
    queued_actions::withdraw(&s, 1, item, true);

    let request = stub::next(&requests);
    assert_eq!(request.line, "POST /api/queued/withdraw HTTP/1.1");
    assert_eq!(request.json(), serde_json::json!({"session": 1, "id": 41}));
    until(&mut s, &mut Tx::default(), |s| {
        s.draft.text.contains("\n\n")
    });
    assert_eq!(s.draft.text, "what I was writing\n\nand my question");
    assert_eq!(s.quotes.of(1), ["quoted words"]);
    assert_eq!(s.mode, SendMode::FollowUp);
    assert_eq!(s.files.paths(1), ["/uploads/shot.png"]);
    assert_eq!(
        s.notice.as_ref().unwrap().said(),
        (Tone::Info, "Added below what you were writing")
    );
}

#[test]
fn a_message_the_agent_already_reads_stays_where_it_is_and_the_person_is_told() {
    for (reply, said) in [
        (
            r#"{"result":"already_placed"}"#,
            "The agent is already reading that message",
        ),
        (
            r#"{"result":"not_found"}"#,
            "The agent is already reading that message",
        ),
    ] {
        let (url, _) = stub::answering(200, reply);
        let mut s = state(&url);
        s.draft = rune::TextEdit::new("mine");
        queued_actions::withdraw(&s, 1, queued(QueuedMode::Steer, "theirs"), true);
        until(&mut s, &mut Tx::default(), |s| s.notice.is_some());
        assert_eq!(s.notice.as_ref().unwrap().said(), (Tone::Error, said));
        assert_eq!(s.draft.text, "mine");
        assert!(s.files.of(1).is_empty());
    }

    // The call itself failed: nothing listens.
    let mut s = state("http://127.0.0.1:9");
    queued_actions::withdraw(&s, 1, queued(QueuedMode::Steer, "x"), false);
    until(&mut s, &mut Tx::default(), |s| s.notice.is_some());
    assert_eq!(
        s.notice.as_ref().unwrap().said(),
        (Tone::Error, "Could not take that message back")
    );
}

#[test]
fn switching_sessions_keeps_each_ones_draft_and_resets_what_belongs_to_the_composer() {
    let mut s = state("http://127.0.0.1:9");
    open(&mut s, 1);
    s.draft.insert("first draft");
    s.mode = SendMode::Interrupt;
    s.queue_open = Some(5);
    open(&mut s, 2);
    assert_eq!(s.draft.text, "");
    assert_eq!((s.mode, s.queue_open), (SendMode::Steer, None));
    s.draft.insert("second draft");
    open(&mut s, 1);
    assert_eq!(s.draft.text, "first draft");
    open(&mut s, 2);
    assert_eq!(s.draft.text, "second draft");
}

fn runtime(s: State, width: f32) -> Runtime<State> {
    let mut rt = Runtime::new(
        s,
        shell::view,
        (width, 844.0),
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    rt.frame(0.0);
    rt
}

fn press(rt: &mut Runtime<State>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    rt.frame(1.0 / 60.0);
}

#[test]
fn arrow_up_and_down_walk_the_sent_messages_and_come_back_to_the_draft() {
    let mut s = state("http://127.0.0.1:9");
    s.history.remember(1, "first");
    s.history.remember(1, "second");
    s.draft = rune::TextEdit::new("unsent");
    let mut rt = runtime(s, 1100.0);
    rt.click("draft");
    rt.frame(1.0 / 60.0);

    press(&mut rt, Key::Up);
    assert_eq!(rt.state.draft.text, "second");
    press(&mut rt, Key::Up);
    assert_eq!(rt.state.draft.text, "first");
    press(&mut rt, Key::Up);
    assert_eq!(
        rt.state.draft.text, "first",
        "the oldest: the key does nothing more"
    );
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Down);
    assert_eq!(rt.state.draft.text, "unsent");
}

#[test]
fn return_sends_but_on_a_touch_screen_it_breaks_the_line_as_web_does_with_a_coarse_pointer() {
    for (touch, sends) in [(false, true), (true, false)] {
        let mut s = state("http://127.0.0.1:9");
        s.draft = rune::TextEdit::new("hello");
        let mut rt = runtime(s, 390.0);
        // A click is a mouse's: the screen says it is touched after it.
        rt.click("draft");
        rt.set_touch_controls(touch);
        rt.frame(1.0 / 60.0);
        press(&mut rt, Key::Enter);
        assert_eq!(rt.state.sent.is_busy(), sends, "touch: {touch}");
        assert_eq!(rt.state.draft.text.contains('\n'), !sends, "touch: {touch}");
    }
}

#[test]
fn the_modes_menu_opens_beside_send_while_a_run_goes_on_and_choosing_sets_the_mode() {
    let mut rt = runtime(state("http://127.0.0.1:9"), 1100.0);
    assert!(rt.find("modes").is_some());
    rt.click("modes");
    rt.frame(1.0 / 60.0);
    assert!(rt.state.modes_menu.is_open());
    rt.click("mode-Queue");
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.mode, SendMode::FollowUp);
    assert!(!rt.state.modes_menu.is_open());

    // With no run there is no choice to make.
    let mut s = state("http://127.0.0.1:9");
    idle(&mut s);
    assert!(runtime(s, 1100.0).find("modes").is_none());
}

#[test]
fn a_waiting_message_has_its_buttons_and_the_composers_status_fields_are_drawn_without_a_name() {
    let (url, requests) = stub::answering(200, r#"{"result":"aborted"}"#);
    let mut s = State::with(Prefs::memory());
    scenes::queue(&mut s);
    s.servers = Servers::new(&url, None);
    let mut rt = runtime(s, 1100.0);
    assert!(rt.find("queued-41/edit").is_some());
    assert!(
        rt.find("queued-43/edit").is_none(),
        "an agent's message is not the person's to send again"
    );
    assert!(rt.find("queued-43/remove").is_some());
    assert!(rt.find("composer-status/context").is_some());
    assert!(
        rt.find("composer-status/elsewhere").is_none(),
        "another place's field"
    );

    rt.click("queued-42/remove");
    assert_eq!(
        stub::next(&requests).json(),
        serde_json::json!({"session": 1, "id": 42})
    );
}

#[test]
fn a_pending_file_can_be_taken_back_with_its_button() {
    let mut s = State::with(Prefs::memory());
    scenes::attach(&mut s);
    let key = s.files.of(1)[0].key;
    let mut rt = runtime(s, 1100.0);
    rt.click(&format!("pending-{key}/remove"));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.files.of(1).len(), 4);
}

#[test]
fn pressing_send_leaves_the_caret_in_the_field() {
    let (url, requests) = stub::answering(202, "{}");
    let mut s = state(&url);
    s.draft = rune::TextEdit::new("keep typing");
    let mut rt = runtime(s, 1100.0);
    rt.click("draft");
    rt.frame(1.0 / 60.0);
    rt.click("send");
    rt.settle_all();
    assert_eq!(stub::next(&requests).json()["text"], "keep typing");
    assert_eq!(rt.presented_focus_key(), Some("draft"));
}

#[test]
fn files_picked_or_dropped_join_the_open_conversation_and_a_drag_over_the_window_says_so() {
    let (url, requests) = stub::answering(201, r#"{"path":"/u/a.txt","name":"a.txt","size":1}"#);
    let mut s = state(&url);
    let dir = std::env::temp_dir().join(format!("pi-durable-drop-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (dropped, picked) = (dir.join("dropped.txt"), dir.join("picked.txt"));
    std::fs::write(&dropped, "d").unwrap();
    std::fs::write(&picked, "p").unwrap();
    s.draft = rune::TextEdit::new("x");
    let mut rt = runtime(s, 1100.0);

    rt.drag_files(vec![dropped.clone()], Some((600.0, 300.0)));
    rt.frame(1.0 / 60.0);
    rt.frame(2.0 / 60.0);
    assert!(rt.state.dropping && rt.find("drop-overlay").is_some());
    rt.drop_files(vec![dropped], Some((600.0, 300.0)));
    rt.frame(1.0 / 60.0);
    assert!(!rt.state.dropping);
    assert_eq!(rt.state.files.of(1)[0].name, "dropped.txt");
    assert_eq!(stub::next(&requests).body, b"d");

    // A folder is not uploaded: its path goes into the draft.
    rt.drag_files(vec![dir.clone()], Some((600.0, 300.0)));
    rt.frame(1.0 / 60.0);
    rt.drop_files(vec![dir.clone()], Some((600.0, 300.0)));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.draft.text, format!("x {} ", dir.display()));
    assert_eq!(rt.state.files.of(1).len(), 1);

    // The picker is the platform's own: answering it attaches what was chosen.
    rt.click("attach");
    rt.frame(1.0 / 60.0);
    assert!(
        rt.file_dialog()
            .is_some_and(|(_, options)| options.title == "Attach files")
    );
    rt.resolve_file_dialog_files(Some(vec![picked])).unwrap();
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.files.of(1)[1].name, "picked.txt");
    assert_eq!(stub::next(&requests).body, b"p");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn with_a_photo_library_the_attach_button_offers_it_beside_the_files_and_picked_photos_join() {
    let (url, requests) = stub::answering(201, r#"{"path":"/u/a.jpg","name":"a.jpg","size":3}"#);
    let mut s = state(&url);
    s.attach_menu = Some(rune_kit::MenuState::default());
    let mut rt = runtime(s, 390.0);

    rt.click("attach");
    rt.frame(1.0 / 60.0);
    assert!(rt.find("attach-files").is_some());
    rt.click("attach-photos");
    rt.frame(1.0 / 60.0);
    assert!(rt.file_dialog().is_some());
    rt.resolve_file_dialog_handles(Some(vec![rune::FileHandle::from_bytes(
        "IMG_1.jpg",
        b"jpg".to_vec(),
    )]))
    .unwrap();
    rt.frame(1.0 / 60.0);
    let file = &rt.state.files.of(1)[0];
    assert!(file.name == "IMG_1.jpg" && file.image);
    assert_eq!(stub::next(&requests).body, b"jpg");
}

#[test]
fn the_modes_menu_closes_when_the_run_ends_so_the_next_one_does_not_open_it() {
    let mut s = state("http://127.0.0.1:9");
    s.modes_menu.open();
    answers(&mut s, &mut Tx::default());
    assert!(s.modes_menu.is_open(), "a run is going: nothing to close");
    idle(&mut s);
    assert!(!s.modes_menu.is_open());

    let busy = serde_json::from_str(r#"{"type":"live","session":1,"live":{"busy":true}}"#);
    s.outbox.send(Frame::Session(1, busy.unwrap())).unwrap();
    answers(&mut s, &mut Tx::default());
    assert!(!s.modes_menu.is_open(), "the next run starts with it shut");
}

#[test]
fn stop_pressed_while_a_send_is_on_its_way_leaves_that_sends_answer_alone() {
    let (url, requests) = stub::answering(202, "{}");
    let mut s = state(&url);
    s.quotes.add(1, "words");
    s.mode = SendMode::Interrupt;
    s.draft = rune::TextEdit::new("one message");
    send(&mut s);
    stop(&mut s);
    assert!(s.sent.is_busy(), "the stop did not take the send's place");

    until(&mut s, &mut Tx::default(), |s| s.draft.text.is_empty());
    assert!(
        s.quotes.of(1).is_empty(),
        "the answer cleared what the send carried"
    );
    assert_eq!(s.mode, SendMode::Steer, "and spent the interrupt");
    let lines: Vec<String> =
        std::iter::from_fn(|| requests.recv_timeout(Duration::from_millis(500)).ok())
            .map(|request| request.line)
            .collect();
    assert!(
        lines.iter().any(|line| line.contains("/api/messages")),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("/api/abort")),
        "{lines:?}"
    );

    // A send is not held up by a stop that is still going.
    s.stopped.request(s.servers.clone(), |_| {
        std::thread::sleep(Duration::from_millis(300));
        Ok((1, Vec::new()))
    });
    s.draft = rune::TextEdit::new("another");
    send(&mut s);
    assert!(s.sent.is_busy());
}

const TAKEN_BACK: &str =
    r#"{"ok":true,"withdrawn":[{"id":7,"mode":"followUp","text":"and the tests"}]}"#;

#[test]
fn a_stop_puts_what_it_took_back_from_the_queue_in_the_composer() {
    let (url, _requests) = stub::answering(202, TAKEN_BACK);
    let mut s = state(&url);
    stop(&mut s);

    until(&mut s, &mut Tx::default(), |s| {
        s.draft.text == "and the tests"
    });
    assert_eq!(s.mode, SendMode::FollowUp, "with the mode it waited in");
}

#[test]
fn an_interrupt_puts_what_it_took_back_from_the_queue_in_the_composer() {
    let (url, _requests) = stub::answering(202, TAKEN_BACK);
    let mut s = state(&url);
    s.mode = SendMode::Interrupt;
    s.draft = rune::TextEdit::new("instead");
    send(&mut s);

    until(&mut s, &mut Tx::default(), |s| {
        s.draft.text == "and the tests"
    });
}

#[test]
fn a_stop_that_fails_says_why() {
    let mut s = state("http://127.0.0.1:9");
    stop(&mut s);
    until(&mut s, &mut Tx::default(), |s| s.composer_error.is_some());
}

#[test]
fn a_file_over_the_servers_limit_fails_at_once_and_is_never_sent() {
    let (url, requests) = stub::answering(201, r#"{"path":"/u/x","name":"x","size":1}"#);
    let mut s = state(&url);
    let file = std::env::temp_dir().join(format!("pi-durable-big-{}.bin", std::process::id()));
    // A sparse file: it claims the size without the disk holding it.
    let big = std::fs::File::create(&file).unwrap();
    big.set_len(attachments::MAX_BYTES + 1).unwrap();
    drop(big);

    attachments::attach(&mut s, 1, vec![Source::Path(file.clone())]);
    until(&mut s, &mut Tx::default(), |s| !s.files.uploading(1));
    assert_eq!(
        s.files.of(1)[0].upload,
        attachments::Upload::Failed(attachments::Failure::TooLarge)
    );
    assert_eq!(
        attachments::Failure::TooLarge.note(),
        "Too large (100 MB at most)"
    );
    assert!(
        requests.try_recv().is_err(),
        "nothing reached the server, not even a probe"
    );
    std::fs::remove_file(file).unwrap();
}

#[test]
fn an_answer_that_changes_nothing_on_screen_is_not_a_change() {
    let (url, _) = stub::answering(200, r#"{"result":"aborted"}"#);
    let mut s = state(&url);
    let mut tx = Tx::default();
    let key = s
        .files
        .add(2, "elsewhere.txt", 0, false, attachments::Upload::Uploading);
    let saved = || protocol::UploadedFile {
        path: "/u/e".into(),
        size: 1.0,
    };
    // The file belongs to a session that is not open, and then to none.
    s.outbox
        .send(Frame::Uploaded {
            session: 2,
            key,
            result: Ok(saved()),
        })
        .unwrap();
    assert!(!answers(&mut s, &mut tx), "another session's chip");
    s.outbox
        .send(Frame::Uploaded {
            session: 2,
            key: 999,
            result: Ok(saved()),
        })
        .unwrap();
    assert!(!answers(&mut s, &mut tx), "a chip that was taken out");
    let here = s
        .files
        .add(1, "here.txt", 0, false, attachments::Upload::Uploading);
    s.outbox
        .send(Frame::Uploaded {
            session: 1,
            key: here,
            result: Ok(saved()),
        })
        .unwrap();
    assert!(answers(&mut s, &mut tx), "the open session's chip settles");

    // A withdrawal that only leaves the queue shows through the next `live` frame, not through its answer.
    let withdrawn = |answer: Result<String, String>| Frame::Withdrawn {
        session: 1,
        item: queued(QueuedMode::Steer, "x"),
        edit: false,
        answer,
    };
    s.outbox.send(withdrawn(Ok("aborted".into()))).unwrap();
    assert!(!answers(&mut s, &mut tx));
    s.outbox.send(withdrawn(Ok("settled".into()))).unwrap();
    assert!(answers(&mut s, &mut tx), "a toast is a change");
}

fn skills() -> Vec<protocol::SkillInfo> {
    vec![protocol::SkillInfo {
        name: "tdd".into(),
        description: "Test-driven development".into(),
    }]
}

fn project_files() -> Vec<String> {
    vec!["web/src/composer/composer.tsx".into(), "README.md".into()]
}

/// The sample session with what `/` and `@` offer, its draft `text`, and the field focused.
fn typing(url: &str, text: &str) -> Runtime<State> {
    let mut s = state(url);
    s.completion.set_skills(skills());
    s.completion.set_files(project_files());
    s.draft = rune::TextEdit::new(text);
    let mut rt = runtime(s, 1100.0);
    rt.click("draft");
    rt.frame(1.0 / 60.0);
    rt
}

const MODELS: &str = r#"{"scoped":[{"provider":"anthropic","id":"claude-sonnet-4-5","name":"Claude Sonnet 4.5","contextWindow":200000,"reasoning":true,"levels":["off","low","high"]}],
 "all":[{"provider":"anthropic","id":"claude-sonnet-4-5","name":"Claude Sonnet 4.5","contextWindow":200000,"reasoning":true,"levels":["off","low","high"]},
        {"provider":"openai","id":"gpt-5","name":"GPT-5","contextWindow":400000,"reasoning":true,"levels":["minimal","medium"]}],
 "default":{"provider":"anthropic","modelId":"claude-sonnet-4-5","thinkingLevel":"high"}}"#;

#[test]
fn the_arrows_tab_enter_and_escape_are_the_lists_while_it_is_open() {
    let mut rt = typing("http://127.0.0.1:9", "/");
    assert_eq!(rt.state.completion.rows(&rt.state.draft).len(), 4);
    press(&mut rt, Key::Down);
    assert_eq!(rt.state.completion.marked, 1);
    press(&mut rt, Key::Up);
    press(&mut rt, Key::Up);
    assert_eq!(
        rt.state.completion.marked, 3,
        "up from the first goes round to the last"
    );
    assert_eq!(
        rt.state.draft.text, "/",
        "the arrows did not walk the history"
    );

    press(&mut rt, Key::Escape);
    assert!(rt.state.completion.rows(&rt.state.draft).is_empty());
    assert_eq!(rt.state.completion.dismissed.as_deref(), Some("/"));
    rt.state.draft = rune::TextEdit::new("/c");
    assert!(
        !rt.state.completion.rows(&rt.state.draft).is_empty(),
        "it opens again as the text changes"
    );
}

#[test]
fn enter_picks_a_row_instead_of_sending_and_tab_takes_a_mention() {
    let mut rt = typing("http://127.0.0.1:9", "/comp");
    press(&mut rt, Key::Enter);
    assert_eq!(
        rt.state.draft.text, "/compact ",
        "a command with arguments leaves room for them"
    );
    assert!(!rt.state.sent.is_busy() && rt.state.commanded.take().is_none());

    let mut rt = typing("http://127.0.0.1:9", "see @comp");
    press(&mut rt, Key::Tab);
    assert_eq!(rt.state.draft.text, "see @web/src/composer/composer.tsx ");
    assert_eq!(
        rt.state.draft.range(),
        (35, 35),
        "the caret is after the mention"
    );
    assert!(rt.state.completion.rows(&rt.state.draft).is_empty());
}

#[test]
fn an_instant_command_picked_clears_the_draft_and_runs_unless_something_is_attached() {
    let (url, requests) = stub::routed(&[
        ("/api/health", 200, "{}"),
        ("POST /api/sessions", 201, r#"{"session":9}"#),
    ]);
    let mut rt = typing(&url, "/n");
    press(&mut rt, Key::Tab);
    assert_eq!(rt.state.draft.text, "");
    let request = stub::next(&requests);
    assert_eq!(request.line, "POST /api/sessions HTTP/1.1");
    // The folder of the session it was typed in.
    assert_eq!(request.json(), serde_json::json!({"cwd": "/home/me/pi"}));
    until(&mut rt.state, &mut Tx::default(), |s| s.current == Some(9));

    // With a file waiting `/new` would be words in a message: it is only filled in.
    let mut rt = typing("http://127.0.0.1:9", "/n");
    rt.state
        .files
        .add_sent(1, &[attachment("a.txt", "/u/a.txt", false)]);
    press(&mut rt, Key::Tab);
    assert_eq!(rt.state.draft.text, "/new");
    assert!(!rt.state.created.is_busy());
}

#[test]
fn compact_goes_to_the_server_with_its_arguments_and_what_it_answers_is_said_as_web_says_it() {
    let (url, requests) = stub::routed(&[
        ("/api/health", 200, "{}"),
        ("POST /api/commands", 200, r#"{"status":"empty"}"#),
    ]);
    let mut rt = typing(&url, "/compact keep the decisions");
    press(&mut rt, Key::Enter);
    assert_eq!(
        rt.state.draft.text, "",
        "a command is not a message: the draft goes"
    );
    assert!(!rt.state.sent.is_busy());
    assert_eq!(
        stub::next(&requests).json(),
        serde_json::json!({"session": 1, "name": "compact", "args": "keep the decisions"})
    );
    until(&mut rt.state, &mut Tx::default(), |s| s.notice.is_some());
    assert_eq!(
        rt.state.notice.as_ref().unwrap().said(),
        (
            Tone::Warn,
            "Nothing to compact: the conversation is too short"
        )
    );
    assert!(
        rt.state.history.of(1).is_empty(),
        "a command is not remembered as a message"
    );

    // A refusal is the server's own sentence.
    let (url, _) = stub::routed(&[
        ("/api/health", 200, "{}"),
        (
            "POST /api/commands",
            400,
            r#"{"error":"the conversation is being compacted"}"#,
        ),
    ]);
    // With the space typed the list is shut, so Enter sends.
    let mut rt = typing(&url, "/compact ");
    press(&mut rt, Key::Enter);
    until(&mut rt.state, &mut Tx::default(), |s| s.notice.is_some());
    assert_eq!(
        rt.state.notice.as_ref().unwrap().said(),
        (Tone::Error, "the conversation is being compacted")
    );
}

#[test]
fn model_opens_the_picker_once_the_models_have_come_and_ok_sets_the_session_and_reads_the_rows() {
    let rows = r#"{"sessions":[{"id":1,"title":"t","busy":false,"archived":false,"activeAt":3,"unseen":false,"model":"openai/gpt-5","thinkingLevel":"medium"}]}"#;
    let (url, requests) = stub::routed(&[
        ("/api/health", 200, "{}"),
        ("GET /api/models", 200, MODELS),
        ("POST /api/agent", 202, r#"{"ok":true}"#),
        ("GET /api/sessions", 200, rows),
    ]);
    let mut rt = typing(&url, "/model");
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.draft.text, "");
    assert!(matches!(rt.state.picker, model_menu::Picker::Loading));
    assert_eq!(stub::next(&requests).line, "GET /api/models HTTP/1.1");
    until(&mut rt.state, &mut Tx::default(), |s| s.picker.is_open());
    rt.frame(1.0 / 60.0);
    assert_eq!(
        rt.state.picker.menu().unwrap().chosen.as_deref(),
        Some("anthropic/claude-sonnet-4-5"),
        "the session's own model is marked"
    );

    // Another model, at a level it has: OK is offered and applies both.
    {
        let menu = rt.state.picker.menu_mut().unwrap();
        menu.tab = model_menu::Tab::All;
        menu.chosen = Some("openai/gpt-5".into());
    }
    rt.frame(1.0 / 60.0);
    rt.click("model-ok");
    rt.frame(1.0 / 60.0);
    let request = stub::next(&requests);
    assert_eq!(request.line, "POST /api/agent HTTP/1.1");
    // The session's `high` is not a level GPT-5 has: it takes its first.
    assert_eq!(
        request.json(),
        serde_json::json!({"session": 1, "model": {"provider": "openai", "modelId": "gpt-5"}, "thinkingLevel": "minimal"})
    );
    assert!(!rt.state.picker.is_open(), "OK shuts the dialog");
    assert_eq!(stub::next(&requests).line, "GET /api/sessions HTTP/1.1");
    until(&mut rt.state, &mut Tx::default(), |s| {
        s.rows.first().and_then(|row| row.model.as_deref()) == Some("openai/gpt-5")
    });
}

#[test]
fn the_chip_names_the_model_and_its_level_and_opens_and_shuts_the_picker() {
    let (url, requests) =
        stub::routed(&[("/api/health", 200, "{}"), ("GET /api/models", 200, MODELS)]);
    let mut rt = typing(&url, "");
    assert!(rt.find("model-chip").is_some());
    rt.click("model-chip");
    rt.frame(1.0 / 60.0);
    assert_eq!(stub::next(&requests).line, "GET /api/models HTTP/1.1");
    // The answer is taken inside an update, as `poll` does, so the window draws what it changed.
    let deadline = Instant::now() + Duration::from_secs(10);
    while !rt.state.picker.is_open() && Instant::now() < deadline {
        rt.update(|s, tx| {
            answers(s, tx);
        });
        std::thread::sleep(Duration::from_millis(20));
    }
    rt.frame(1.0 / 60.0);
    rt.settle_all();
    assert!(rt.find("model-search").is_some(), "the dialog is on screen");
    // Escape shuts it, as the dialog's own close does.
    press(&mut rt, Key::Escape);
    rt.settle_all();
    assert!(!rt.state.picker.is_open());
}

#[test]
fn a_failed_load_says_so_and_the_picker_stays_shut() {
    let mut s = state("http://127.0.0.1:9");
    let mut tx = Tx::default();
    model_menu::toggle(&mut s);
    until(&mut s, &mut tx, |s| s.notice.is_some());
    assert!(matches!(s.picker, model_menu::Picker::Closed));
    assert_eq!(
        s.notice.as_ref().unwrap().said(),
        (Tone::Error, "Could not load the models")
    );
}

#[test]
fn a_change_of_scoped_models_asks_the_server_and_reads_the_lists_again() {
    let (url, requests) = stub::routed(&[
        ("/api/health", 200, "{}"),
        ("POST /api/scoped", 200, r#"{}"#),
        ("DELETE /api/scoped", 200, r#"{}"#),
        ("POST /api/default", 200, r#"{}"#),
        ("GET /api/models", 200, MODELS),
    ]);
    let mut s = state(&url);
    let gpt = serde_json::from_str::<protocol::Models>(MODELS)
        .unwrap()
        .all[1]
        .clone();
    model_menu::set_scoped(&mut s, &gpt, true);
    assert_eq!(
        stub::next(&requests).json(),
        serde_json::json!({"provider": "openai", "modelId": "gpt-5"})
    );
    assert_eq!(stub::next(&requests).line, "GET /api/models HTTP/1.1");
    model_menu::set_scoped(&mut s, &gpt, false);
    assert_eq!(stub::next(&requests).line, "DELETE /api/scoped HTTP/1.1");
    model_menu::make_default(&mut s, &gpt, "medium");
    // The list read after the removal may arrive first.
    let request = std::iter::from_fn(|| Some(stub::next(&requests)))
        .find(|request| request.line.starts_with("POST /api/default"))
        .unwrap();
    assert_eq!(request.line, "POST /api/default HTTP/1.1");
    assert_eq!(
        request.json(),
        serde_json::json!({"model": {"provider": "openai", "modelId": "gpt-5"}, "thinkingLevel": "medium"})
    );
}

#[test]
fn a_refresh_that_fails_says_so_even_after_the_picker_was_shut_and_a_late_answer_changes_nothing() {
    let mut s = state("http://127.0.0.1:9");
    let mut tx = Tx::default();
    // The picker was open, a change was asked for, and it was shut before the answer.
    assert!(model_menu::loaded(&mut s, &mut tx, Err("down".into())));
    assert_eq!(
        s.notice.as_ref().unwrap().said(),
        (Tone::Error, "Could not change the models")
    );
    assert!(matches!(s.picker, model_menu::Picker::Closed));

    s.notice = None;
    let models = serde_json::from_str::<protocol::Models>(MODELS).unwrap();
    assert!(
        !model_menu::loaded(&mut s, &mut tx, Ok(models.clone())),
        "lists for a shut picker are nothing to draw"
    );
    s.picker = model_menu::Picker::opened(models.clone(), None);
    assert!(
        model_menu::loaded(&mut s, &mut tx, Ok(models)),
        "an open one shows them"
    );
}

/// An open picker over the sample session (Sonnet at `high`), its models from `MODELS`.
fn picking(url: &str, width: f32) -> Runtime<State> {
    let mut s = state(url);
    let models = serde_json::from_str::<protocol::Models>(MODELS).unwrap();
    s.picker = model_menu::Picker::opened(models, Some("anthropic/claude-sonnet-4-5".into()));
    let mut rt = runtime(s, width);
    rt.settle_all();
    rt
}

#[test]
fn enter_on_make_default_is_that_buttons_and_enter_in_the_search_or_on_a_level_applies_the_model() {
    let (url, requests) = stub::routed(&[
        ("/api/health", 200, "{}"),
        ("POST /api/default", 200, "{}"),
        ("GET /api/models", 200, MODELS),
        ("POST /api/agent", 202, "{}"),
        ("GET /api/sessions", 200, r#"{"sessions":[]}"#),
    ]);
    let mut rt = picking(&url, 1100.0);
    // A level other than the default's, so Make default is offered; the marked model is not the session's.
    {
        let menu = rt.state.picker.menu_mut().unwrap();
        menu.thinking = Some("low".into());
        menu.tab = model_menu::Tab::All;
        menu.chosen = Some("openai/gpt-5".into());
    }
    rt.frame(1.0 / 60.0);
    // Tab from the search reaches Make default, which is next in the dialog.
    press(&mut rt, Key::Tab);
    rt.settle_all();
    assert_eq!(rt.presented_focus_key(), Some("model-default"));
    press(&mut rt, Key::Enter);
    let request = stub::next(&requests);
    assert_eq!(
        request.line, "POST /api/default HTTP/1.1",
        "Enter pressed the button it is on"
    );
    assert_eq!(
        request.json(),
        serde_json::json!({"model": {"provider": "openai", "modelId": "gpt-5"}, "thinkingLevel": "minimal"})
    );
    assert!(
        rt.state.picker.is_open(),
        "the dialog stays open, and the session is untouched"
    );
    assert!(
        requests
            .recv_timeout(Duration::from_millis(300))
            .iter()
            .all(|r| !r.line.contains("/api/agent")),
        "no model was applied"
    );

    // In the search the same key applies the marked model.
    rt.update(|_, tx| tx.focus("model-search", true));
    rt.settle_all();
    press(&mut rt, Key::Enter);
    let applied = std::iter::from_fn(|| requests.recv_timeout(Duration::from_secs(5)).ok())
        .find(|request| request.line.contains("/api/agent"))
        .expect("Enter in the search applies");
    assert_eq!(applied.json()["model"]["modelId"], "gpt-5");
    assert!(!rt.state.picker.is_open());
}

#[test]
fn enter_on_a_thinking_level_applies_the_model_as_web_does() {
    let (url, requests) = stub::routed(&[
        ("/api/health", 200, "{}"),
        ("POST /api/agent", 202, "{}"),
        ("GET /api/sessions", 200, r#"{"sessions":[]}"#),
    ]);
    let mut rt = picking(&url, 1100.0);
    rt.state.picker.menu_mut().unwrap().chosen = Some("openai/gpt-5".into());
    rt.frame(1.0 / 60.0);
    // Tab from the search: Make default, then the levels.
    press(&mut rt, Key::Tab);
    press(&mut rt, Key::Tab);
    rt.settle_all();
    assert!(
        rt.presented_focus_key()
            .is_some_and(|key| key.starts_with("segment")),
        "a level has the focus, not the search: {:?}",
        rt.presented_focus_key()
    );
    press(&mut rt, Key::Enter);
    let applied = std::iter::from_fn(|| requests.recv_timeout(Duration::from_secs(5)).ok())
        .find(|request| request.line.contains("/api/agent"))
        .expect("Enter on a level applies");
    assert_eq!(applied.json()["model"]["modelId"], "gpt-5");
}

#[test]
fn the_phone_picker_keeps_clear_of_the_notch_the_home_indicator_and_the_keyboard() {
    let mut rt = picking("http://127.0.0.1:9", 390.0);
    rt.set_safe_area([47.0, 0.0, 34.0, 0.0]);
    rt.frame(1.0 / 60.0);
    rt.settle_all();
    let at = |rt: &Runtime<State>, key: &str| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap()
            .rect
    };
    let (header, footer_ok) = (at(&rt, "model-tabs"), at(&rt, "model-ok"));
    assert!(
        header[1] >= 47.0,
        "the title row starts below the notch: {header:?}"
    );
    assert!(
        footer_ok[1] + footer_ok[3] <= 844.0 - 34.0,
        "OK ends above the home indicator: {footer_ok:?}"
    );

    rt.set_keyboard_inset(300.0);
    rt.frame(1.0 / 60.0);
    rt.settle_all();
    let footer_ok = at(&rt, "model-ok");
    assert!(
        footer_ok[1] + footer_ok[3] <= 844.0 - 300.0,
        "OK ends above the keyboard: {footer_ok:?}"
    );
}

fn field_height(rt: &Runtime<State>) -> f32 {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("scroll") && e.path.contains("compose"))
        .expect("the field's scroll box is on screen")
        .rect[3]
}

#[test]
fn the_field_is_two_lines_when_empty_and_grows_to_ten() {
    let line = crate::theme::text::INTERFACE.line_height;
    let height = |text: &str| {
        let mut s = state("http://127.0.0.1:9");
        s.draft = rune::TextEdit::new(text);
        field_height(&runtime(s, 1100.0))
    };
    assert_eq!(height(""), 2.0 * line, "web's rows=2");
    assert_eq!(height("a\nb"), 2.0 * line);
    assert_eq!(height("a\nb\nc"), 3.0 * line);
    let twelve = (0..12)
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(height(&twelve), 10.0 * line, "web's max-h-[10lh]");
}

#[test]
fn opening_a_session_gives_its_field_the_keyboard_unless_a_finger_is_in_use() {
    let focused = |touch: bool| {
        let mut s = state("http://127.0.0.1:9");
        s.history.remember(1, "sent before");
        // The home page: no composer, so no field has the keyboard until a session opens.
        crate::stream::leave(&mut s);
        let mut rt = runtime(s, 1100.0);
        rt.set_touch_controls(touch);
        rt.frame(1.0 / 60.0);
        rt.update(|s, _| open(s, 1));
        rt.frame(1.0 / 60.0);
        rt.frame(1.0 / 60.0);
        // The history is the field's own: it walks only when the field has the keys.
        press(&mut rt, Key::Up);
        rt.state.draft.text.clone()
    };
    assert_eq!(focused(false), "sent before");
    assert_eq!(focused(true), "");
}

#[test]
fn a_session_that_opens_under_an_overlay_does_not_take_the_keyboard_from_it() {
    let (url, requests) = stub::routed(&[
        ("/api/health", 200, "{}"),
        ("POST /api/sessions", 201, r#"{"session":9}"#),
    ]);
    let mut s = state(&url);
    crate::stream::leave(&mut s);
    let mut rt = runtime(s, 1100.0);
    // The sidebar's search has the keyboard when `/new` is answered.
    rt.update(crate::shell::sessions::search::start);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.presented_focus_key(), Some("search-box"));
    rt.update(|s, _| new_session(s, None));
    stub::next(&requests);
    until(&mut rt.state, &mut Tx::default(), |s| s.current == Some(9));
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.current, Some(9));
    assert_ne!(rt.presented_focus_key(), Some("draft"));
}
