//! Server-sent events, as the server writes them: `data:` lines ending in a blank line, and `:`
//! comments (the heartbeat) that carry nothing.

use std::io::{self, BufRead};

/// Calls `on` with the data of every event until the stream ends, or `on` returns false. A block of comments
/// alone (the heartbeat) reaches `on` as an empty string, so a reader that waits on a quiet stream still gets
/// to look at its own flags.
pub fn read(mut reader: impl BufRead, mut on: impl FnMut(&str) -> bool) -> io::Result<()> {
    let mut data = String::new();
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return Ok(());
        }
        let line = line.trim_end_matches(['\n', '\r']);
        if line.is_empty() {
            if !on(&data) {
                return Ok(());
            }
            data.clear();
        } else if let Some(value) = line.strip_prefix("data:") {
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(value.strip_prefix(' ').unwrap_or(value));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_end_at_a_blank_line_and_comments_carry_nothing() {
        let stream =
            ": heartbeat\n\ndata: {\"a\":1}\n\ndata: one\ndata:two\r\n\r\ndata: unfinished";
        let mut seen = Vec::new();
        read(stream.as_bytes(), |data| {
            seen.push(data.to_owned());
            true
        })
        .unwrap();
        assert_eq!(seen, ["", "{\"a\":1}", "one\ntwo"]);
    }
}
