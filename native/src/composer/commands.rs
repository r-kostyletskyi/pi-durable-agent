//! The commands the composer runs itself instead of sending them as words (web's `submit` in
//! `composer.tsx`): `/new` opens a session in this one's folder, `/model` opens the model picker and
//! `/compact [instructions]` summarizes the earlier messages through `POST /api/commands`.

use super::notice::{self, Tone};
use crate::protocol::CommandStatus;
use crate::{State, api};

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    New,
    Model,
    /// With the instructions that follow it, which may be none.
    Compact(String),
}

/// The command a message is, if it is one: a draft that is only `/name` or `/name arguments`. Words with
/// quotes in front, or with files, are a message that happens to start with a slash, and `/new` and `/model`
/// take no arguments, so `/new foo` is a message too.
pub fn parse(written: &str, has_quotes: bool, has_files: bool) -> Option<Command> {
    if has_quotes {
        return None;
    }
    let rest = written.strip_prefix('/')?;
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    let (name, after) = rest.split_at(end);
    // `\w+` and then nothing or whitespace: `/new-x` is not a command.
    if name.is_empty() || (!after.is_empty() && !after.starts_with(char::is_whitespace)) {
        return None;
    }
    let args = after.trim();
    match name {
        "new" if args.is_empty() && !has_files => Some(Command::New),
        "model" if args.is_empty() && !has_files => Some(Command::Model),
        "compact" if !has_files => Some(Command::Compact(args.to_owned())),
        _ => None,
    }
}

/// The folder `session` works in; without one the server starts in its own, as web falls back to the server's.
fn cwd_of(s: &State, session: u64) -> Option<String> {
    s.rows
        .iter()
        .find(|row| row.id == session)
        .and_then(|row| row.cwd.clone())
}

/// Where a new session starts when nothing asked for a folder: the open session's, and on the home page
/// that of the one worked in last, which is the newest row.
pub fn folder_to_start(s: &State) -> Option<String> {
    let session = s.current.or_else(|| s.rows.first().map(|row| row.id))?;
    cwd_of(s, session)
}

/// Starts a session in `cwd` (`POST /api/sessions`); `answers` opens it once the server has made it.
pub fn new_session(s: &mut State, cwd: Option<String>) {
    s.created.request(s.servers.clone(), move |servers| {
        api::create_session(&servers.current(), cwd.as_deref())
    });
}

/// Runs `command` for the open `session`; its answers come back through `answers`.
pub fn run(s: &mut State, session: u64, command: Command) {
    match command {
        Command::New => {
            let cwd = cwd_of(s, session);
            new_session(s, cwd);
        }
        Command::Model => super::model_menu::toggle(s),
        Command::Compact(args) => {
            s.commanded.request(s.servers.clone(), move |servers| {
                api::run_command(&servers.current(), session, "compact", &args)
            });
        }
    }
}

/// What the server said to `/compact`: nothing for a run that started, a warning for nothing to do, the
/// server's own words for a refusal.
pub fn said(s: &mut State, tx: &mut rune::Tx, answer: Result<CommandStatus, String>) -> bool {
    match answer {
        Ok(CommandStatus::Started) => return false,
        Ok(CommandStatus::Empty) => notice::say(
            s,
            tx,
            Tone::Warn,
            "Nothing to compact: the conversation is too short",
        ),
        Err(message) => notice::say(s, tx, Tone::Error, message),
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draft_is_a_command_only_when_it_is_nothing_but_one() {
        assert_eq!(parse("/new", false, false), Some(Command::New));
        assert_eq!(parse("/model", false, false), Some(Command::Model));
        assert_eq!(
            parse("/compact", false, false),
            Some(Command::Compact(String::new()))
        );
        assert_eq!(
            parse("/compact keep the decisions\nand the paths", false, false),
            Some(Command::Compact("keep the decisions\nand the paths".into()))
        );
        assert_eq!(
            parse("/compact   ", false, false),
            Some(Command::Compact(String::new()))
        );
    }

    #[test]
    fn words_that_only_look_like_one_are_a_message() {
        for text in [
            "/new foo",
            "/model gpt",
            "/new-x",
            "/skill:tdd fix it",
            "/",
            "/ new",
            "hello /new",
            "/a/b",
            "//new",
        ] {
            assert_eq!(parse(text, false, false), None, "{text}");
        }
        // Quotes in front make it a message; files do for the two with no arguments and for `/compact` too.
        assert_eq!(parse("/compact", true, false), None);
        assert_eq!(parse("/new", true, false), None);
        assert_eq!(parse("/new", false, true), None);
        assert_eq!(parse("/model", false, true), None);
        assert_eq!(parse("/compact", false, true), None);
    }

    #[test]
    fn the_command_body_is_what_the_server_reads() {
        assert_eq!(
            api::command_body(7, "compact", "keep it short"),
            serde_json::json!({"session": 7, "name": "compact", "args": "keep it short"})
        );
    }
}
