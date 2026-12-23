use std::sync::mpsc::channel;

use rune::{TextEdit, Tx};

use super::*;
use crate::api::Servers;
use crate::prefs::Prefs;
use crate::scenes;

#[test]
fn the_last_session_reopens_once_the_first_list_shows_it_and_a_gone_one_is_dropped() {
    let list = r#"{"type":"sessions","sessions":[{"id":2,"title":"a","busy":false,"archived":false,"activeAt":1,"unseen":false}]}"#;
    for (last, opened) in [(2, Some(2)), (9, None)] {
        let mut s = State::with(Prefs::memory());
        s.restore = Some(last);
        let event = serde_json::from_str(list).unwrap();
        s.outbox.send(Frame::List(Ok(event))).unwrap();
        answers(&mut s, &mut Tx::default());
        assert_eq!(s.current, opened);
        assert_eq!(s.restore, None);
    }
}

#[test]
fn the_list_stream_is_connected_from_its_first_frame_until_it_drops_and_its_error_shows_only_without_rows()
 {
    let mut s = State::with(Prefs::memory());
    let mut tx = Tx::default();
    assert!(
        !s.connected,
        "nothing has come yet: offline, as web's `connected`"
    );

    let down = |s: &State| s.outbox.send(Frame::List(Err("no server".into()))).unwrap();
    down(&s);
    assert!(answers(&mut s, &mut tx), "an empty list says why");
    assert!(matches!(&s.status, Status::Failed(why) if why == "no server"));

    let list = r#"{"type":"sessions","sessions":[{"id":2,"title":"a","busy":false,"archived":false,"activeAt":1,"unseen":false}]}"#;
    s.outbox
        .send(Frame::List(Ok(serde_json::from_str(list).unwrap())))
        .unwrap();
    assert!(answers(&mut s, &mut tx));
    assert!(s.connected);
    assert!(matches!(s.status, Status::Ready));

    // Rows already shown stay while the stream reconnects; the bar says offline, and a repeat changes nothing.
    down(&s);
    assert!(answers(&mut s, &mut tx), "the bar's word changed");
    assert!(!s.connected && matches!(s.status, Status::Ready) && s.rows.len() == 1);
    down(&s);
    assert!(!answers(&mut s, &mut tx));
}

#[test]
fn a_send_the_server_refuses_keeps_the_draft_and_says_why() {
    let mut s = State::with(Prefs::memory());
    scenes::sample(&mut s);
    // Nothing listens on the discard port: the send fails at once, and no real server is reached.
    s.servers = Servers::new("http://127.0.0.1:9", None);
    s.draft = TextEdit::new("keep me");
    composer::send(&mut s);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while s.composer_error.is_none() && std::time::Instant::now() < deadline {
        answers(&mut s, &mut Tx::default());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(s.composer_error.is_some());
    assert_eq!(s.draft.text, "keep me");
}

/// A server that answers every request with `{}`, telling the body of each to the channel.
fn taking_bodies() -> (String, std::sync::mpsc::Receiver<String>) {
    use std::io::{BufRead, BufReader, Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (told, bodies) = channel();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut length = 0;
            let mut line = String::new();
            while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap_or(0);
                }
                line.clear();
            }
            let mut body = vec![0; length];
            let _ = reader.read_exact(&mut body);
            let _ = told.send(String::from_utf8_lossy(&body).into_owned());
            let _ = stream
                .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{}");
        }
    });
    (url, bodies)
}

#[test]
fn a_message_goes_out_behind_its_quotes_which_are_cleared_once_it_went_and_not_the_ones_added_meanwhile()
 {
    let (url, bodies) = taking_bodies();
    let mut s = State::with(Prefs::memory());
    scenes::sample(&mut s);
    s.servers = Servers::new(&url, None);
    s.quotes.add(1, "first words");
    s.draft = TextEdit::new("  and my question  ");
    composer::send(&mut s);
    s.quotes.add(1, "words added while it was on its way");

    // The first request is the server probe, which has no body.
    let body = std::iter::from_fn(|| bodies.recv_timeout(std::time::Duration::from_secs(10)).ok())
        .find(|body| !body.is_empty())
        .expect("the message reached the server");
    let sent: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(sent["text"], "> first words\n\nand my question");
    assert_eq!(sent["session"], 1);

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !s.draft.text.is_empty() && std::time::Instant::now() < deadline {
        answers(&mut s, &mut Tx::default());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(s.draft.text.is_empty());
    assert_eq!(s.quotes.of(1), ["words added while it was on its way"]);
}

#[test]
fn quotes_alone_are_a_message_and_a_refused_send_keeps_them() {
    let mut s = State::with(Prefs::memory());
    scenes::sample(&mut s);
    s.servers = Servers::new("http://127.0.0.1:9", None);
    s.quotes.add(1, "only words");
    composer::send(&mut s);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while s.composer_error.is_none() && std::time::Instant::now() < deadline {
        answers(&mut s, &mut Tx::default());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(
        s.composer_error.is_some(),
        "the send was made, with nothing but a quote"
    );
    assert_eq!(s.quotes.of(1), ["only words"]);
}

#[test]
fn a_second_send_while_the_first_is_on_its_way_does_nothing() {
    let (url, bodies) = taking_bodies();
    let mut s = State::with(Prefs::memory());
    scenes::sample(&mut s);
    s.servers = Servers::new(&url, None);
    s.quotes.add(1, "words");
    s.draft = TextEdit::new("once");
    composer::send(&mut s);
    composer::send(&mut s);

    let sent: Vec<String> = std::iter::from_fn(|| {
        bodies
            .recv_timeout(std::time::Duration::from_millis(1500))
            .ok()
    })
    .filter(|body| !body.is_empty())
    .collect();
    assert_eq!(sent.len(), 1, "{sent:?}");
}
