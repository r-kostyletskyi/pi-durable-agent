//! Words quoted from an answer, ported from `web/src/lib/quote.ts` and the per-session list of
//! `web/src/sdk/composer.ts`: they wait above the composer, and go out as blockquotes in front of the
//! message, which the transcript reads back as quote cards.

use std::collections::HashMap;

/// The text as a blockquote, line by line: what the model reads when a message starts with a quote.
fn quote_block(text: &str) -> String {
    text.trim()
        .split('\n')
        .map(|line| {
            if line.trim().is_empty() {
                ">".to_owned()
            } else {
                format!("> {line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Quotes, then what the person wrote after them, as the one message that is sent.
pub fn with_quotes(quotes: &[String], text: &str) -> String {
    let body = text.trim();
    if quotes.is_empty() {
        return body.to_owned();
    }
    // A blank line between them, so each quote is its own blockquote: the way the composer showed them.
    let quoted = quotes
        .iter()
        .map(|quote| quote_block(quote))
        .collect::<Vec<_>>()
        .join("\n\n");
    if body.is_empty() {
        quoted
    } else {
        format!("{quoted}\n\n{body}")
    }
}

/// A message that starts with blockquotes: the words taken from answers, and the person's own after them.
pub fn split_quote(text: &str) -> Option<(Vec<String>, String)> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut quotes: Vec<String> = Vec::new();
    let mut quoted: Vec<&str> = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let line = lines[at];
        if let Some(rest) = line.strip_prefix('>') {
            quoted.push(rest.strip_prefix(' ').unwrap_or(rest));
            at += 1;
            continue;
        }
        // A blank line between two blockquotes, or after the last one.
        if !line.trim().is_empty() || quoted.is_empty() {
            break;
        }
        quotes.push(quoted.join("\n").trim().to_owned());
        quoted.clear();
        at += 1;
    }
    if !quoted.is_empty() {
        quotes.push(quoted.join("\n").trim().to_owned());
    }
    quotes.retain(|quote| !quote.is_empty());
    (!quotes.is_empty()).then(|| (quotes, lines[at..].join("\n").trim().to_owned()))
}

/// Words taken from an answer and waiting above a session's composer, oldest first.
#[derive(Default)]
pub struct Quotes(HashMap<u64, Vec<String>>);

impl Quotes {
    pub fn of(&self, session: u64) -> &[String] {
        self.0.get(&session).map_or(&[], Vec::as_slice)
    }

    /// Adds `text`, trimmed; a quote already waiting, or nothing, is not added.
    pub fn add(&mut self, session: u64, text: &str) {
        let quoted = text.trim();
        if quoted.is_empty() || self.of(session).iter().any(|held| held == quoted) {
            return;
        }
        self.0.entry(session).or_default().push(quoted.to_owned());
    }

    /// Drops the quotes that went out in a message, or the one the person took back; ones added
    /// while a message was on its way stay.
    pub fn remove(&mut self, session: u64, gone: &[String]) {
        if let Some(held) = self.0.get_mut(&session) {
            held.retain(|quote| !gone.contains(quote));
            if held.is_empty() {
                self.0.remove(&session);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(quotes: &[&str]) -> Vec<String> {
        quotes.iter().map(|quote| (*quote).to_owned()).collect()
    }

    #[test]
    fn a_quote_goes_out_as_a_blockquote_and_comes_back_with_the_words_written_after_it() {
        let text = "First line\n\nlast line";
        let sent = with_quotes(&said(&[text]), "  What about this?  ");

        assert_eq!(sent, "> First line\n>\n> last line\n\nWhat about this?");
        assert_eq!(
            split_quote(&sent),
            Some((said(&[text]), "What about this?".to_owned()))
        );
        assert_eq!(
            split_quote(&with_quotes(&said(&[text]), "")),
            Some((said(&[text]), String::new()))
        );
        assert_eq!(with_quotes(&[], "  plain text  "), "plain text");
        assert_eq!(split_quote("plain text"), None);
        assert_eq!(split_quote(">"), None);
    }

    #[test]
    fn several_quotes_stay_apart_so_each_comes_back_as_the_words_it_was() {
        let sent = with_quotes(&said(&["one", "two\nlines"]), "mine");

        assert_eq!(quote_block("one"), "> one");
        assert_eq!(sent, "> one\n\n> two\n> lines\n\nmine");
        assert_eq!(
            split_quote(&sent),
            Some((said(&["one", "two\nlines"]), "mine".to_owned()))
        );
        assert_eq!(
            split_quote(&with_quotes(&said(&["one", "two"]), "")),
            Some((said(&["one", "two"]), String::new()))
        );
    }

    #[test]
    fn quotes_are_held_per_session_until_removed_or_sent() {
        let mut quotes = Quotes::default();
        quotes.add(700, " a quote ");
        quotes.add(700, "a quote");
        quotes.add(700, "another");
        quotes.add(700, "  ");
        assert_eq!(quotes.of(700), ["a quote", "another"]);
        assert!(quotes.of(701).is_empty());

        quotes.remove(700, &said(&["a quote"]));
        assert_eq!(quotes.of(700), ["another"]);

        quotes.add(700, "third");
        quotes.remove(700, &said(&["another"]));
        assert_eq!(quotes.of(700), ["third"], "one added while sending stays");
        quotes.remove(700, &said(&["third"]));
        assert!(quotes.of(700).is_empty());
    }
}
