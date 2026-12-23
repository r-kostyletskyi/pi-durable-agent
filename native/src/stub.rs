//! A local server for tests: it answers every request with one fixed reply and tells each request it got
//! to a channel, so a test sees what the client sent without reaching a real server.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{Receiver, channel};

/// What one request carried.
pub struct Request {
    /// `POST /api/files HTTP/1.1`.
    pub line: String,
    /// Names lower-cased.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(held, _)| held == name)
            .map(|(_, value)| value.as_str())
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).unwrap_or_default()
    }
}

/// A server on a free port that answers `status` with `reply` as a JSON body; the address, and the requests.
pub fn answering(status: u16, reply: &'static str) -> (String, Receiver<Request>) {
    routed(&[("", status, reply)])
}

/// Like `answering`, with a reply per route: the first whose text the request line (`POST /api/files HTTP/1.1`)
/// contains answers it, and a request none fits gets `404`.
pub fn routed(routes: &[(&'static str, u16, &'static str)]) -> (String, Receiver<Request>) {
    let routes = routes.to_vec();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (told, requests) = channel();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            let _ = reader.read_line(&mut line);
            let mut headers = Vec::new();
            let mut length = 0;
            let mut header = String::new();
            while reader.read_line(&mut header).is_ok_and(|n| n > 2) {
                if let Some((name, value)) = header.trim_end().split_once(':') {
                    let (name, value) = (name.to_ascii_lowercase(), value.trim().to_owned());
                    if name == "content-length" {
                        length = value.parse().unwrap_or(0);
                    }
                    headers.push((name, value));
                }
                header.clear();
            }
            let mut body = vec![0; length];
            let _ = reader.read_exact(&mut body);
            let request_line = line.trim_end().to_owned();
            let _ = told.send(Request {
                line: request_line.clone(),
                headers,
                body,
            });
            let (status, reply) = routes
                .iter()
                .find(|(route, ..)| request_line.contains(route))
                .map_or((404, "{}"), |&(_, status, reply)| (status, reply));
            let _ = write!(
                stream,
                "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}",
                reply.len()
            );
        }
    });
    (url, requests)
}

/// The first request that is not the client's probe of which server is up (`GET /api/health`).
pub fn next(requests: &Receiver<Request>) -> Request {
    std::iter::from_fn(|| {
        requests
            .recv_timeout(std::time::Duration::from_secs(10))
            .ok()
    })
    .find(|request| !request.line.contains("/api/health"))
    .expect("a request reached the server")
}
