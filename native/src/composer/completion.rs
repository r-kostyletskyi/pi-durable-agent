//! What the composer offers as words are typed: commands and skills after a `/` at the start, and the
//! project's files after an `@` (web's `completion/candidate.ts` and `use-completion.ts`). The list is
//! `rune-kit`'s `PopupList`, anchored above the box, where web hand-builds a `cmdk` popup.

use std::cell::RefCell;
use std::rc::Rc;

use rune::{Align, Cx, El, Key, Side, row as row_, text};
use rune_kit::{PopupItem, PopupList};

use crate::State;
use crate::api;
use crate::fuzzy::fuzzy_score;
use crate::protocol::SkillInfo;
use crate::theme::text as type_;

/// What the composer runs itself instead of saying something; the names `command` matches on.
const COMMANDS: [(&str, &str, bool); 3] = [
    ("new", "Open a new session in this folder", false),
    ("model", "Choose the model for this session", false),
    ("compact", "Summarize the earlier messages", true),
];

const FILE_MATCHES: usize = 30;
/// Web's `max-h-64`: where the list stops growing and scrolls.
const MAX_HEIGHT: f32 = 256.0;

/// A command with no arguments: picking it runs it, there is nothing left to type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Instant {
    New,
    Model,
}

/// One row of the list. `replace` is the part of the text the pick takes the place of (a byte range);
/// without it the pick is the whole text.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub label: String,
    pub description: String,
    pub insert: String,
    pub replace: Option<(usize, usize)>,
    pub instant: Option<Instant>,
}

/// What follows the `/` of a draft that is only a command's name so far: `/`, `/ne`, `/skill:tdd`, in
/// lower case. `None` once there is a space or anything else: then the command is typed, not searched.
pub fn typed(text: &str) -> Option<String> {
    let name = text.strip_prefix('/')?;
    let name = name.strip_prefix("skill:").unwrap_or(name);
    name.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        .then(|| name.to_lowercase())
}

/// What follows an `@` that starts a word just before the caret, wherever the caret is in the text, and
/// where that `@` is: `("src/ap", 5)` for `see @src/ap`.
pub fn mention(before_caret: &str) -> Option<(&str, usize)> {
    let word = before_caret
        .rfind(|c: char| c.is_whitespace() || c == '@')
        .map_or(0, |at| {
            at + before_caret[at..].chars().next().map_or(1, char::len_utf8)
        });
    let at = before_caret[..word].strip_suffix('@')?.len();
    let starts_word = before_caret[..at]
        .chars()
        .next_back()
        .is_none_or(char::is_whitespace);
    starts_word.then(|| (&before_caret[word..], at))
}

/// Commands and skills whose name matches what follows `/`, the closest first: a letter anywhere in a name
/// finds it, and typing one more letter only takes matches away.
pub fn slash_candidates(typed: &str, skills: &[SkillInfo]) -> Vec<Candidate> {
    let commands = COMMANDS.iter().map(|&(name, description, takes_args)| {
        (
            name.to_owned(),
            Candidate {
                label: format!("/{name}"),
                description: description.to_owned(),
                insert: format!("/{name}{}", if takes_args { " " } else { "" }),
                replace: None,
                instant: match name {
                    "new" => Some(Instant::New),
                    "model" => Some(Instant::Model),
                    _ => None,
                },
            },
        )
    });
    let skills = skills.iter().map(|skill| {
        (
            skill.name.clone(),
            Candidate {
                label: format!("/skill:{}", skill.name),
                description: skill.description.clone(),
                insert: format!("/skill:{} ", skill.name),
                replace: None,
                instant: None,
            },
        )
    });
    let mut found: Vec<(f64, Candidate)> = commands
        .chain(skills)
        .filter_map(|(name, candidate)| Some((fuzzy_score(&name, typed)?, candidate)))
        .collect();
    // Stable, as web's `toSorted`: equal scores keep the commands' order, the commands before the skills.
    found.sort_by(|left, right| right.0.total_cmp(&left.0));
    found.into_iter().map(|(_, candidate)| candidate).collect()
}

/// The project files a `@` mention can mean: the shortest first when nothing follows it, else the closest.
pub fn matching_files(project: &[String], mentioned: Option<&str>) -> Vec<String> {
    let Some(mentioned) = mentioned else {
        return Vec::new();
    };
    // JavaScript's `length`, which is what web orders by.
    let length = |path: &str| path.encode_utf16().count();
    let usable = project
        .iter()
        .filter(|path| !path.chars().any(char::is_whitespace));
    if mentioned.is_empty() {
        let mut all: Vec<&String> = usable.collect();
        all.sort_by_key(|path| length(path));
        return all.into_iter().take(FILE_MATCHES).cloned().collect();
    }
    let mut found: Vec<(f64, &String)> = usable
        .filter_map(|path| Some((fuzzy_score(path, mentioned)?, path)))
        .collect();
    found.sort_by(|left, right| {
        right
            .0
            .total_cmp(&left.0)
            .then_with(|| length(left.1).cmp(&length(right.1)))
    });
    found
        .into_iter()
        .take(FILE_MATCHES)
        .map(|(_, path)| path.clone())
        .collect()
}

/// The rows for `text` with the caret at byte `caret`. `dismissed` is the text Escape closed the list on: it
/// opens again as soon as the text changes.
pub fn candidates(
    text: &str,
    caret: usize,
    skills: &[SkillInfo],
    files: &[String],
    dismissed: Option<&str>,
) -> Vec<Candidate> {
    if dismissed == Some(text) {
        return Vec::new();
    }
    if let Some(typed) = typed(text) {
        return slash_candidates(&typed, skills);
    }
    let caret = caret.min(text.len());
    let Some((mentioned, at)) = text
        .get(..caret)
        .and_then(mention)
        .map(|(word, at)| (word.to_owned(), at))
    else {
        return Vec::new();
    };
    matching_files(files, Some(&mentioned))
        .into_iter()
        .map(|path| {
            let (folder, name) = path
                .rsplit_once('/')
                .map_or(("", path.as_str()), |(a, b)| (a, b));
            Candidate {
                label: name.to_owned(),
                description: folder.to_owned(),
                insert: format!("@{path} "),
                replace: Some((at, caret)),
                instant: None,
            }
        })
        .collect()
}

/// What picking a row does to the composer.
#[derive(Debug, PartialEq, Eq)]
pub enum Pick {
    /// The field becomes this text with the caret at `caret`; `close` keeps the list shut until it changes.
    Text {
        text: String,
        caret: usize,
        close: bool,
    },
    /// The draft is cleared and the command runs.
    Run(Instant),
}

/// `instant_ok`: nothing is attached or quoted, so a command with no arguments may run at once.
pub fn pick(candidate: &Candidate, text: &str, instant_ok: bool) -> Pick {
    if let Some((from, to)) = candidate.replace {
        let next = format!(
            "{}{}{}",
            &text[..from],
            candidate.insert,
            &text[to.min(text.len())..]
        );
        return Pick::Text {
            text: next,
            caret: from + candidate.insert.len(),
            close: false,
        };
    }
    match candidate.instant {
        Some(instant) if instant_ok => Pick::Run(instant),
        _ => Pick::Text {
            text: candidate.insert.clone(),
            caret: candidate.insert.len(),
            close: true,
        },
    }
}

/// What a key does while the list is open.
#[derive(Debug, PartialEq, Eq)]
pub enum KeyStep {
    /// The mark moves to this row.
    Mark(usize),
    Pick,
    /// Escape: the list closes until the text changes.
    Dismiss,
    /// The key is not the list's.
    Pass,
}

/// One key with `len` rows and the mark at `marked`: the arrows move it round, Tab or Enter (not Shift+Enter)
/// pick, Escape closes.
pub fn key_step(len: usize, marked: usize, key: &Key, shift: bool) -> KeyStep {
    if len == 0 {
        return KeyStep::Pass;
    }
    match key {
        Key::Down => KeyStep::Mark((marked + 1) % len),
        Key::Up => KeyStep::Mark((marked + len - 1) % len),
        Key::Tab => KeyStep::Pick,
        Key::Enter if !shift => KeyStep::Pick,
        Key::Escape => KeyStep::Dismiss,
        _ => KeyStep::Pass,
    }
}

/// What the rows were made from: the text and caret, whether Escape shut them, and which lists they were
/// ranked against.
struct Made {
    text: String,
    caret: usize,
    dismissed: Option<String>,
    lists: u64,
    rows: Rc<Vec<Candidate>>,
}

/// What is offered in the open session: its skills and files, and which row the mark is on.
#[derive(Default)]
pub struct Completion {
    skills: Vec<SkillInfo>,
    files: Vec<String>,
    /// Counts the changes of `skills` and `files`, which the cached rows are valid for.
    lists: u64,
    pub marked: usize,
    pub dismissed: Option<String>,
    /// The rows of the last text and caret: a view and a key press ask for them again and again, and ranking
    /// thousands of files is not worth repeating for the same words.
    made: RefCell<Option<Made>>,
    #[cfg(test)]
    pub ranked: std::cell::Cell<usize>,
}

impl Completion {
    pub fn set_skills(&mut self, skills: Vec<SkillInfo>) {
        self.skills = skills;
        self.lists += 1;
    }

    pub fn set_files(&mut self, files: Vec<String>) {
        self.files = files;
        self.lists += 1;
    }

    /// What is offered for the field as it is now.
    pub fn rows(&self, field: &rune::TextEdit) -> Rc<Vec<Candidate>> {
        let caret = field.range().0;
        let mut made = self.made.borrow_mut();
        if let Some(held) = made.as_ref()
            && held.text == field.text
            && held.caret == caret
            && held.dismissed == self.dismissed
            && held.lists == self.lists
        {
            return Rc::clone(&held.rows);
        }
        #[cfg(test)]
        self.ranked.set(self.ranked.get() + 1);
        let rows = Rc::new(candidates(
            &field.text,
            caret,
            &self.skills,
            &self.files,
            self.dismissed.as_deref(),
        ));
        *made = Some(Made {
            text: field.text.clone(),
            caret,
            dismissed: self.dismissed.clone(),
            lists: self.lists,
            rows: Rc::clone(&rows),
        });
        rows
    }
}

/// Asks for the open session's skills and files, as web does when a composer mounts: both come back through
/// `answers`, and an answer for another session is dropped.
pub fn fetch(s: &State, session: u64) {
    s.skills.request(s.servers.clone(), move |servers| {
        (session, api::skills(&servers.current(), session))
    });
    s.project_files.request(s.servers.clone(), move |servers| {
        (session, api::project_files(&servers.current(), session))
    });
}

/// The list above the box, anchored to it and as wide: nothing while there is nothing to offer.
pub fn view(s: &State, cx: &Cx<State>, layer: &mut Vec<El>) {
    let rows = s.completion.rows(&s.draft);
    if rows.is_empty() {
        return;
    }
    let t = &s.theme;
    let marked = s.completion.marked.min(rows.len() - 1);
    let width = cx.layout_size("compose").map_or(320.0, |[width, _]| width);
    let items = rows.iter().map(|row| {
        // The name and its words on one baseline, the words straight after it, as web's `items-baseline`.
        let name = text(row.label.clone()).font(type_::CODE).color(t.ink);
        let words = text(row.description.clone())
            .font(type_::META)
            .color(t.faint)
            .truncate()
            .shrink()
            .min_w(0.0);
        // What is read out is the name and its words, which the row shows.
        PopupItem::new(
            row.insert.clone(),
            format!("{} {}", row.label, row.description),
        )
        .label_with(row_().center_y().gap(8.0).child(name).child(words))
    });
    let chosen = Rc::clone(&rows);
    PopupList::new("completion", "compose")
        .anchored("compose", Side::Top, Align::Start, 6.0)
        .width(width)
        .max_height(MAX_HEIGHT)
        .items(items)
        .active(Some(marked))
        .label("Completions")
        .surface_fill(t.panel)
        // The field keeps the keys and the caret: the list is only pointed at.
        .non_blocking_dismiss(true)
        .on_choose(move |s: &mut State, id: &str, _: &mut rune::Tx| {
            if let Some(row) = chosen.iter().find(|row| row.insert == id) {
                super::pick_candidate(s, row);
            }
        })
        .build(t.kit(), layer);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skill(name: &str) -> SkillInfo {
        SkillInfo {
            name: name.into(),
            description: format!("does {name}"),
        }
    }

    fn labels(rows: &[Candidate]) -> Vec<&str> {
        rows.iter().map(|row| row.label.as_str()).collect()
    }

    fn paths(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn a_slash_alone_offers_the_commands_then_the_skills() {
        let rows = slash_candidates("", &[skill("tdd"), skill("rune")]);
        assert_eq!(
            labels(&rows),
            ["/new", "/model", "/compact", "/skill:tdd", "/skill:rune"]
        );
        assert_eq!(rows[0].instant, Some(Instant::New));
        assert_eq!(rows[1].instant, Some(Instant::Model));
        assert_eq!(rows[2].instant, None);
        assert_eq!(
            rows[2].insert, "/compact ",
            "a command with arguments leaves room for them"
        );
        assert_eq!(rows[0].insert, "/new");
        assert_eq!(rows[3].insert, "/skill:tdd ");
    }

    #[test]
    fn typing_more_letters_only_takes_matches_away_and_the_closest_name_comes_first() {
        let skills = [skill("tdd"), skill("commit-message")];
        // Read off `slashCandidates`: "me" is in "commit-message" as a word and only spread out in "model".
        assert_eq!(
            labels(&slash_candidates("me", &skills)),
            ["/skill:commit-message", "/model"]
        );
        assert_eq!(
            labels(&slash_candidates("mo", &skills)),
            ["/model"],
            "no `o` follows an `m` in commit-message"
        );
        assert_eq!(
            labels(&slash_candidates("c", &skills))[..2],
            ["/compact", "/skill:commit-message"],
            "equal scores keep the commands before the skills"
        );
        assert_eq!(labels(&slash_candidates("model", &skills)), ["/model"]);
        assert!(slash_candidates("zzz", &skills).is_empty());
    }

    #[test]
    fn a_draft_is_a_command_search_only_while_it_is_a_slash_and_a_name() {
        assert_eq!(typed("/"), Some(String::new()));
        assert_eq!(typed("/Ne"), Some("ne".into()));
        assert_eq!(typed("/skill:tdd"), Some("tdd".into()));
        assert_eq!(typed("/skillx"), Some("skillx".into()));
        assert_eq!(typed("/new "), None, "a space ends the search");
        assert_eq!(typed("/a/b"), None);
        assert_eq!(typed("hi /new"), None);
        assert_eq!(typed(""), None);
    }

    #[test]
    fn an_at_starts_a_mention_only_at_the_start_of_a_word_before_the_caret() {
        assert_eq!(mention("@src/ap"), Some(("src/ap", 0)));
        assert_eq!(mention("see @src"), Some(("src", 4)));
        assert_eq!(mention("see\n@"), Some(("", 4)));
        assert_eq!(mention("mail me@host"), None, "an @ inside a word");
        assert_eq!(mention("@a @b"), Some(("b", 3)));
        assert_eq!(mention("@a b"), None, "the word ended");
        assert_eq!(mention("@@x"), None);
        assert_eq!(mention("héllo @é"), Some(("é", 7)));
    }

    #[test]
    fn files_come_shortest_first_with_nothing_typed_and_closest_first_otherwise() {
        let files = paths(&[
            "web/src/composer/composer.tsx",
            "a.ts",
            "my file.ts",
            "web/app.ts",
            "b.ts",
        ]);
        assert_eq!(
            matching_files(&files, Some("")),
            [
                "a.ts",
                "b.ts",
                "web/app.ts",
                "web/src/composer/composer.tsx"
            ],
            "a name with a space is not a mention, and equal lengths keep their order"
        );
        assert_eq!(
            matching_files(&files, Some("comp"))[0],
            "web/src/composer/composer.tsx"
        );
        assert!(matching_files(&files, None).is_empty());
        assert!(matching_files(&files, Some("zzz")).is_empty());

        let many: Vec<String> = (0..50).map(|n| format!("f{n:02}.ts")).collect();
        assert_eq!(matching_files(&many, Some("")).len(), FILE_MATCHES);
        // On a tie in score the shorter path wins.
        let tie = paths(&["aaaa/x.ts", "x.ts"]);
        assert_eq!(matching_files(&tie, Some("x.ts")), ["x.ts", "aaaa/x.ts"]);
    }

    #[test]
    fn a_file_row_is_its_name_over_its_folder_and_replaces_the_mention() {
        let rows = candidates(
            "look at @comp",
            13,
            &[],
            &paths(&["web/src/composer.tsx", "README.md"]),
            None,
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].label, "composer.tsx");
        assert_eq!(rows[0].description, "web/src");
        assert_eq!(rows[0].insert, "@web/src/composer.tsx ");
        assert_eq!(rows[0].replace, Some((8, 13)));
        let top = candidates("@read", 5, &[], &paths(&["README.md"]), None);
        assert_eq!(
            (top[0].label.as_str(), top[0].description.as_str()),
            ("README.md", "")
        );
        // The caret decides, not the end of the text.
        let mid = candidates("@re and more", 3, &[], &paths(&["README.md"]), None);
        assert_eq!(mid[0].replace, Some((0, 3)));
        assert!(candidates("no mention here", 5, &[], &paths(&["a"]), None).is_empty());
    }

    #[test]
    fn escape_shuts_the_list_until_the_text_changes() {
        let skills = [skill("tdd")];
        assert!(!candidates("/", 1, &skills, &[], None).is_empty());
        assert!(candidates("/", 1, &skills, &[], Some("/")).is_empty());
        assert!(!candidates("/m", 2, &skills, &[], Some("/")).is_empty());
        assert!(candidates("@", 1, &[], &paths(&["a"]), Some("@")).is_empty());
    }

    #[test]
    fn a_pick_replaces_the_mention_or_fills_the_field_or_runs_an_instant_command() {
        let rows = candidates("see @comp now", 9, &[], &paths(&["web/composer.tsx"]), None);
        assert_eq!(
            pick(&rows[0], "see @comp now", true),
            Pick::Text {
                text: "see @web/composer.tsx  now".into(),
                caret: 4 + "@web/composer.tsx ".len(),
                close: false
            }
        );
        let commands = slash_candidates("", &[skill("tdd")]);
        assert_eq!(pick(&commands[0], "/", true), Pick::Run(Instant::New));
        assert_eq!(pick(&commands[1], "/", true), Pick::Run(Instant::Model));
        // With something attached or quoted `/new` is text: it goes as a message, so it is only filled in.
        assert_eq!(
            pick(&commands[0], "/", false),
            Pick::Text {
                text: "/new".into(),
                caret: 4,
                close: true
            }
        );
        assert_eq!(
            pick(&commands[2], "/", true),
            Pick::Text {
                text: "/compact ".into(),
                caret: 9,
                close: true
            }
        );
        assert_eq!(
            pick(&commands[3], "/", true),
            Pick::Text {
                text: "/skill:tdd ".into(),
                caret: 11,
                close: true
            }
        );
    }

    #[test]
    fn the_rows_are_ranked_once_for_the_same_words_and_again_when_anything_they_depend_on_changes()
    {
        let mut completion = Completion::default();
        completion.set_files(paths(&["a/b.ts", "README.md"]));
        let mut field = rune::TextEdit::new("see @b");
        for _ in 0..5 {
            assert_eq!(completion.rows(&field).len(), 1);
        }
        assert_eq!(completion.ranked.get(), 1, "five views, one ranking");

        field.insert("x");
        assert!(completion.rows(&field).is_empty());
        field.set_caret(1);
        completion.rows(&field);
        assert_eq!(completion.ranked.get(), 3, "new text, then a new caret");

        completion.set_files(paths(&["a/bx.ts"]));
        assert_eq!(
            completion.rows(&field).len(),
            0,
            "the caret is before the mention"
        );
        field.set_caret(field.text.len());
        assert_eq!(completion.rows(&field).len(), 1, "new lists");
        completion.dismissed = Some(field.text.clone());
        assert!(completion.rows(&field).is_empty(), "Escape shuts the list");
    }

    #[test]
    fn the_arrows_move_the_mark_round_and_tab_or_enter_pick_and_escape_closes() {
        let step = |key: Key, shift| key_step(3, 0, &key, shift);
        assert_eq!(step(Key::Down, false), KeyStep::Mark(1));
        assert_eq!(
            step(Key::Up, false),
            KeyStep::Mark(2),
            "up from the first goes to the last"
        );
        assert_eq!(key_step(3, 2, &Key::Down, false), KeyStep::Mark(0));
        assert_eq!(step(Key::Tab, false), KeyStep::Pick);
        assert_eq!(step(Key::Tab, true), KeyStep::Pick);
        assert_eq!(step(Key::Enter, false), KeyStep::Pick);
        assert_eq!(
            step(Key::Enter, true),
            KeyStep::Pass,
            "Shift+Enter still breaks the line"
        );
        assert_eq!(step(Key::Escape, false), KeyStep::Dismiss);
        assert_eq!(step(Key::Left, false), KeyStep::Pass);
        assert_eq!(
            key_step(0, 0, &Key::Enter, false),
            KeyStep::Pass,
            "no list, no keys"
        );
    }
}
