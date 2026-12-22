//! What a group of steps says about itself, ported from `web/src/lib/step-summary.ts`: the line over
//! a folded group ("Thought, read 2 files and ran 3 commands") and what each call came to ("89 lines",
//! "+3 −1", "48 passed · 1 failed").
//!
//! Web reads output with regular expressions; here each is a small scan with the same boundaries.

use serde_json::Value;

use crate::diff::diff_counts;
use crate::turns::{Step, StepStatus, ToolStep};

/// A string or number argument of a call, as JavaScript's `String(value)` says it.
pub fn arg_of(args: Option<&Value>, key: &str) -> Option<String> {
    match args?.get(key)? {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// The skill a step loaded: Pi loads one by reading its `<name>/SKILL.md`.
pub fn skill_of(step: &Step) -> Option<String> {
    let Step::Tool(tool) = step else { return None };
    if tool.name != "read" {
        return None;
    }
    let path = arg_of(tool.args, "path")?;
    let name = path.strip_suffix("/SKILL.md")?.rsplit('/').next()?;
    (!name.is_empty()).then(|| name.to_owned())
}

/// The one argument that says what a call was about: its path, command, or pattern.
pub fn subject_of(name: &str, args: Option<&Value>) -> Option<String> {
    ["path", "command", "pattern", "url", "query", "name"]
        .iter()
        .filter_map(|key| arg_of(args, key))
        .find(|value| !value.is_empty())
        .map(|value| {
            if name == "bash" {
                value.lines().next().unwrap_or("").to_owned()
            } else {
                value
            }
        })
}

fn plural(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}

fn line_count(text: &str) -> usize {
    if text.is_empty() {
        0
    } else {
        text.split('\n').count()
    }
}

/// JavaScript's `\w`.
fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Whether `word` stands in `text` between two word boundaries.
fn has_word(text: &str, words: &[&str]) -> bool {
    text.split(|c: char| !is_word(c))
        .any(|part| words.contains(&part))
}

/// A command that makes a commit: `commit` as git's own subcommand, not a word inside another
/// argument (`git log --grep=commit`, `cat commit.md`).
fn commits(command: &str) -> bool {
    command.match_indices("git").any(|(at, _)| {
        let (before, rest) = (&command[..at], &command[at + 3..]);
        if before.chars().next_back().is_some_and(is_word) || rest.starts_with(is_word) {
            return false;
        }
        // Git's own words, up to the next command; a newline there is itself the whitespace before `commit`.
        let stop = rest.find(['|', ';', '&', '\n']).unwrap_or(rest.len());
        rest.char_indices()
            .take_while(|(at, _)| *at <= stop)
            .any(|(at, c)| {
                c.is_whitespace()
                    && rest[at + c.len_utf8()..]
                        .strip_prefix("commit")
                        .is_some_and(|after| !after.starts_with(is_word))
            })
    })
}

/// A picture a group's calls returned: the entry that holds it, and where inside it.
#[derive(Debug, PartialEq)]
pub struct GroupImage {
    pub entry: u64,
    pub index: usize,
    pub name: String,
}

/// The last segment of a path: what the person calls the file.
fn file_name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Every picture a group's calls returned, in the order they came: one call's, then the next call's. Its
/// name is the file it was read from: "read image 1" says nothing about which screenshot this is.
pub fn images_of(steps: &[Step]) -> Vec<GroupImage> {
    steps
        .iter()
        .filter_map(|step| match step {
            Step::Tool(tool) => tool
                .result
                .filter(|result| result.images > 0)
                .map(|result| (tool, result)),
            Step::Thinking { .. } => None,
        })
        .flat_map(|(tool, result)| {
            let file = arg_of(tool.args, "path").map(|path| file_name_of(&path).to_owned());
            let label = file
                .clone()
                .unwrap_or_else(|| format!("{} image", tool.name));
            (0..result.images).map(move |index| GroupImage {
                entry: result.entry,
                index,
                // One picture is the file itself; several need telling apart.
                name: match &file {
                    Some(file) if result.images == 1 => file.clone(),
                    _ => format!("{label} {}", index + 1),
                },
            })
        })
        .collect()
}

/// "Thought, read 2 files and ran 3 commands": each kind of step once, in the order Pi first did it.
pub fn summarize(steps: &[Step], thinking: bool) -> String {
    struct Did {
        verb: String,
        // noun → the things counted, each once
        nouns: Vec<(&'static str, Vec<String>)>,
    }
    let mut did: Vec<Did> = Vec::new();
    // A script's calls count as what they did, as if Pi had made each one itself.
    let flat: Vec<Step> = steps
        .iter()
        .flat_map(|step| match step {
            Step::Tool(tool) if !tool.calls.is_empty() => {
                tool.calls.iter().cloned().map(Step::Tool).collect()
            }
            _ => vec![step.clone()],
        })
        .collect();
    for step in &flat {
        let (verb, noun, by): (String, Option<&'static str>, Option<&str>) = match step {
            Step::Thinking { .. } => ("thought".into(), None, None),
            Step::Tool(tool)
                if tool.name == "bash"
                    && commits(&arg_of(tool.args, "command").unwrap_or_default()) =>
            {
                // The commit is a command, but a group that folded one should say so by itself.
                ("committed".into(), None, None)
            }
            Step::Tool(_) if skill_of(step).is_some() => {
                ("loaded".into(), Some("skill"), Some("path"))
            }
            Step::Tool(tool) => match tool.name {
                "read" => ("read".into(), Some("file"), Some("path")),
                "edit" => ("edited".into(), Some("file"), Some("path")),
                "write" => ("wrote".into(), Some("file"), Some("path")),
                "bash" => ("ran".into(), Some("command"), None),
                "grep" | "find" => ("searched".into(), None, None),
                "ls" => ("listed".into(), Some("folder"), Some("path")),
                other => (format!("used {other}"), None, None),
            },
        };
        let at = did
            .iter()
            .position(|each| each.verb == verb)
            .unwrap_or_else(|| {
                did.push(Did {
                    verb,
                    nouns: Vec::new(),
                });
                did.len() - 1
            });
        if let (Step::Tool(tool), Some(noun)) = (step, noun) {
            // A nested call shares its caller's id; its key is its own.
            let thing = by.and_then(|by| arg_of(tool.args, by)).unwrap_or_else(|| {
                if tool.nested {
                    tool.key.clone()
                } else {
                    tool.id.to_owned()
                }
            });
            let nouns = &mut did[at].nouns;
            let slot = nouns
                .iter()
                .position(|(each, _)| *each == noun)
                .unwrap_or_else(|| {
                    nouns.push((noun, Vec::new()));
                    nouns.len() - 1
                });
            if !nouns[slot].1.contains(&thing) {
                nouns[slot].1.push(thing);
            }
        }
    }
    let only = did.len() == 1;
    let mut parts: Vec<String> = did
        .iter()
        .map(|each| {
            let said = if each.verb == "thought" && thinking && only {
                "thinking"
            } else {
                &each.verb
            };
            let counted: Vec<String> = each
                .nouns
                .iter()
                .map(|(noun, things)| plural(things.len(), noun))
                .collect();
            if counted.is_empty() {
                said.to_owned()
            } else {
                format!("{said} {}", counted.join(", "))
            }
        })
        .collect();
    let last = parts.pop().unwrap_or_default();
    let line = if parts.is_empty() {
        last
    } else {
        format!("{} and {last}", parts.join(", "))
    };
    let mut chars = line.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// A test run's outcome from what it printed, as in "48 passed · 1 failed · 3.1s": for a command that
/// runs tests, or output with a runner's own summary.
pub fn test_outcome(text: &str, command: &str) -> Option<TestOutcome> {
    let runs_tests = has_word(
        &command.to_ascii_lowercase(),
        &[
            "test", "tests", "spec", "jest", "vitest", "pytest", "mocha", "ava", "tap", "rspec",
            "phpunit", "ctest",
        ],
    );
    let runner_summary = text.lines().any(|line| {
        ["# pass ", "ℹ pass ", "Tests: "]
            .iter()
            .any(|start| line.starts_with(start))
    });
    if !runs_tests && !runner_summary {
        return None;
    }
    let passed = count(text, "pass", "passed", "passing")?;
    let failed = count(text, "fail", "failed", "failing").unwrap_or(0);
    // A `duration_ms` that is no number says no time, and does not fall back to another reading.
    let seconds = text
        .match_indices("duration_ms ")
        .find_map(|(at, said)| number(&text[at + said.len()..]))
        .map(|ms| ms / 1000.0)
        .or_else(|| seconds_in(text))
        .filter(|seconds| seconds.is_finite());
    let mut parts = vec![format!("{passed} passed")];
    if failed > 0 {
        parts.push(format!("{failed} failed"));
    }
    if let Some(seconds) = seconds {
        parts.push(if seconds < 10.0 {
            format!("{seconds:.1}s")
        } else {
            format!("{}s", seconds.round())
        });
    }
    Some(TestOutcome {
        text: parts.join(" · "),
        passed,
        failed,
    })
}

#[derive(Debug, PartialEq)]
pub struct TestOutcome {
    pub text: String,
    pub passed: u64,
    pub failed: u64,
}

/// Node's own count first ("ℹ pass 48"), then Jest's and Vitest's line for tests ("Tests: 1 failed,
/// 47 passed"), then any "N passed" or "N passing".
fn count(text: &str, node: &str, word: &str, ing: &str) -> Option<u64> {
    let node_line = text.lines().find_map(|line| {
        let rest = line.strip_prefix('#').or_else(|| line.strip_prefix('ℹ'))?;
        digits(
            rest.strip_prefix(' ')?
                .strip_prefix(node)?
                .strip_prefix(' ')?,
        )
    });
    let tests_line = text.lines().find_map(|line| {
        let rest = line.trim_start().strip_prefix("Tests")?;
        let rest = rest.strip_prefix(':').unwrap_or(rest);
        rest.starts_with(char::is_whitespace)
            .then(|| number_before(rest, &[word], false))
            .flatten()
    });
    node_line
        .or(tests_line)
        .or_else(|| number_before(text, &[word, ing], true))
}

/// The first run of digits at the start of `text`.
fn digits(text: &str) -> Option<u64> {
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    text[..end].parse().ok()
}

/// The first "N word" in `text`: `bounded` is `\bN word\b`, else N is any run of digits.
fn number_before(text: &str, words: &[&str], bounded: bool) -> Option<u64> {
    text.char_indices()
        .filter(|(at, c)| {
            c.is_ascii_digit()
                && !text[..*at]
                    .chars()
                    .next_back()
                    .is_some_and(|before| before.is_ascii_digit() || (bounded && is_word(before)))
        })
        .find_map(|(at, _)| {
            let run = digits(&text[at..])?;
            let after = text[at..].trim_start_matches(|c: char| c.is_ascii_digit());
            let rest = after.strip_prefix(' ')?;
            words
                .iter()
                .any(|word| {
                    rest.strip_prefix(word)
                        .is_some_and(|tail| !bounded || !tail.chars().next().is_some_and(is_word))
                })
                .then_some(run)
        })
}

/// `[\d.]+` at the start of `text` read as JavaScript's `Number` does: `None` where there is none,
/// NaN for a run that is no number ("1.2.3").
fn number(text: &str) -> Option<f64> {
    let end = text
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(text.len());
    (end > 0).then(|| text[..end].parse().unwrap_or(f64::NAN))
}

/// `\b(?:in|Duration|Time:)\s+([\d.]+)\s?s\b`: "in 3.1s", "Time:  12.4 s". The earliest match of any
/// of the three, as the alternation finds it.
fn seconds_in(text: &str) -> Option<f64> {
    ["in", "Duration", "Time:"]
        .iter()
        .filter_map(|word| {
            text.match_indices(word).find_map(|(at, _)| {
                if text[..at].chars().next_back().is_some_and(is_word) {
                    return None;
                }
                let rest = &text[at + word.len()..];
                let spaced = rest.trim_start();
                if spaced.len() == rest.len() {
                    return None;
                }
                let value = number(spaced)?;
                let tail = spaced.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
                let tail = tail.strip_prefix(char::is_whitespace).unwrap_or(tail);
                let after = tail.strip_prefix('s')?;
                (!after.chars().next().is_some_and(is_word)).then_some((at, value))
            })
        })
        .min_by_key(|(at, _)| *at)
        .map(|(_, value)| value)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tone {
    Ok,
    Danger,
}

/// What a finished call came to, on the right of its line.
#[derive(Debug, PartialEq)]
pub struct Outcome {
    pub text: String,
    pub tone: Option<Tone>,
    /// Lines an edit put in and took out, drawn in two colours.
    pub counts: Option<(usize, usize)>,
}

impl Outcome {
    fn said(text: impl Into<String>) -> Option<Self> {
        Some(Self {
            text: text.into(),
            tone: None,
            counts: None,
        })
    }
}

/// Lines an edit put in and took out, from its `edits` argument.
fn edit_counts(args: Option<&Value>) -> Option<(usize, usize)> {
    let edits = args?.get("edits")?.as_array()?;
    let lines = |each: &Value, key| arg_of(Some(each), key).map_or(0, |text| line_count(&text));
    Some(edits.iter().fold((0, 0), |(added, removed), each| {
        (
            added + lines(each, "newText"),
            removed + lines(each, "oldText"),
        )
    }))
}

/// What a script's calls did, for its line: "read 2 files and ran 1 command".
pub fn calls_summary(step: &ToolStep) -> Option<String> {
    if step.calls.is_empty() {
        return None;
    }
    let steps: Vec<Step> = step.calls.iter().cloned().map(Step::Tool).collect();
    let line = summarize(&steps, false);
    let mut chars = line.chars();
    chars
        .next()
        .map(|first| first.to_lowercase().chain(chars).collect())
}

/// Calls that failed: the step's own, or else the ones it made itself.
pub fn failed_calls(step: &ToolStep) -> usize {
    step.calls
        .iter()
        .filter(|call| call.status == StepStatus::Error)
        .count()
}

/// What a finished call came to: "89 lines", "+3 −1", "no output".
pub fn outcome_of(step: &ToolStep) -> Option<Outcome> {
    let Some(result) = step.result else {
        return (step.status == StepStatus::Stopped)
            .then(|| Outcome::said("did not run"))
            .flatten();
    };
    // A nested call's output stayed with its caller: only a failure has words to show.
    if step.nested && !result.is_error {
        return None;
    }
    // A script that ran fine but whose calls failed says how many, which its output may not.
    let failed = failed_calls(step);
    if failed > 0 && !result.is_error {
        return Some(Outcome {
            text: format!("{failed} failed"),
            tone: Some(Tone::Danger),
            counts: None,
        });
    }
    let text = result.text.trim();
    let command = arg_of(step.args, "command").unwrap_or_default();
    let tests = (step.name == "bash")
        .then(|| test_outcome(text, &command))
        .flatten();
    // Before the error: a run whose tests failed exits non-zero, and its counts say more than its exit code.
    if let Some(tests) = tests {
        return Some(Outcome {
            tone: Some(if tests.failed > 0 || result.is_error {
                Tone::Danger
            } else {
                Tone::Ok
            }),
            text: tests.text,
            counts: None,
        });
    }
    if result.is_error {
        let lower = text.to_ascii_lowercase();
        if ["aborted", "interrupted"].iter().any(|word| {
            lower.match_indices(word).any(|(at, _)| {
                !lower[..at].chars().next_back().is_some_and(is_word)
                    && !lower[at + word.len()..].chars().next().is_some_and(is_word)
            })
        }) {
            return Some(Outcome {
                text: "stopped".into(),
                tone: Some(Tone::Danger),
                counts: None,
            });
        }
        let first = text
            .lines()
            .map(|line| strip_tag(line.trim()))
            .find(|line| !line.is_empty() && !is_harness_tag(line))
            .unwrap_or("failed");
        let shown = if first.chars().count() > 48 {
            format!("{}…", first.chars().take(47).collect::<String>())
        } else {
            first.to_owned()
        };
        return Some(Outcome {
            text: shown,
            tone: Some(Tone::Danger),
            counts: None,
        });
    }
    if result.images > 0 {
        return Outcome::said(plural(result.images, "image"));
    }
    // A cut output cannot be counted.
    let counted = (!result.truncated).then(|| line_count(text));
    match step.name {
        "edit" => result
            .diff
            .and_then(diff_counts)
            .or_else(|| edit_counts(step.args))
            .map(|(added, removed)| Outcome {
                text: format!("+{added} −{removed}"),
                tone: Some(Tone::Ok),
                counts: Some((added, removed)),
            }),
        "write" => arg_of(step.args, "content").map(|content| Outcome {
            text: format!("+{}", line_count(&content)),
            tone: Some(Tone::Ok),
            counts: None,
        }),
        "read" | "bash" => Outcome::said(match counted {
            None => "long output".to_owned(),
            Some(0) => "no output".to_owned(),
            Some(count) => plural(count, "line"),
        }),
        "grep" => Outcome::said(if text.starts_with("No matches") {
            "no matches".to_owned()
        } else {
            counted.map_or("many matches".to_owned(), |count| {
                plural(count, "match").replace("matchs", "matches")
            })
        }),
        "find" | "ls" => Outcome::said(counted.map_or("many".to_owned(), |count| {
            if step.name == "ls" {
                plural(count, "entry").replace("entrys", "entries")
            } else {
                plural(count, "file")
            }
        })),
        _ => None,
    }
}

/// A line without the harness's "[error]" tag in front of it.
fn strip_tag(line: &str) -> &str {
    line.strip_prefix('[')
        .and_then(|rest| rest.split_once(']'))
        .filter(|(tag, _)| {
            !tag.is_empty() && tag.chars().all(|c| is_word(c) || c == ' ' || c == '-')
        })
        .map_or(line, |(_, rest)| rest.trim_start())
}

/// The harness's own tags around its errors: `<harness>`, `</harness>`.
fn is_harness_tag(line: &str) -> bool {
    line.strip_prefix('<')
        .and_then(|rest| rest.strip_suffix('>'))
        .map(|name| name.strip_prefix('/').unwrap_or(name))
        .is_some_and(|name| !name.is_empty() && name.chars().all(|c| is_word(c) || c == '-'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::turns::ToolResult;

    fn tool<'a>(
        name: &'a str,
        args: Option<&'a Value>,
        result: Option<(&'a str, bool)>,
    ) -> ToolStep<'a> {
        ToolStep {
            key: "k".into(),
            id: "c",
            name,
            args,
            status: match result {
                Some((_, true)) => StepStatus::Error,
                Some(_) => StepStatus::Done,
                None => StepStatus::Done,
            },
            result: result.map(|(text, is_error)| ToolResult {
                entry: 1,
                diff: None,
                text,
                is_error,
                truncated: false,
                images: 0,
                at: None,
                duration_ms: None,
                calls: &[],
            }),
            calls: Vec::new(),
            nested: false,
        }
    }

    fn json(text: &str) -> Value {
        serde_json::from_str(text).unwrap()
    }

    fn said(step: &ToolStep) -> (String, Option<Tone>) {
        let outcome = outcome_of(step).unwrap();
        (outcome.text, outcome.tone)
    }

    #[test]
    fn a_commit_leaves_the_plain_runs_and_a_word_in_another_argument_is_not_one() {
        let (commit, test) = (
            json(r#"{"command":"git add -A && git commit -m 'x'"}"#),
            json(r#"{"command":"pnpm test"}"#),
        );
        let steps = [
            Step::Tool(tool("bash", Some(&commit), None)),
            Step::Tool(tool("bash", Some(&test), None)),
        ];
        assert_eq!(summarize(&steps, false), "Committed and ran 1 command");

        let (log, cat) = (
            json(r#"{"command":"git log --grep=commit -1"}"#),
            json(r#"{"command":"cat commit.md"}"#),
        );
        let steps = [
            Step::Tool(tool("bash", Some(&log), None)),
            Step::Tool(ToolStep {
                id: "d",
                ..tool("bash", Some(&cat), None)
            }),
        ];
        assert_eq!(summarize(&steps, false), "Ran 2 commands");
    }

    #[test]
    fn a_scripts_calls_count_as_what_they_did_and_its_line_says_so() {
        let (a, b, test) = (
            json(r#"{"path":"a.ts"}"#),
            json(r#"{"path":"b.ts"}"#),
            json(r#"{"command":"pnpm test"}"#),
        );
        fn call<'a>(name: &'a str, args: &'a Value, at: usize, failed: bool) -> ToolStep<'a> {
            ToolStep {
                key: format!("k/c{at}"),
                nested: true,
                ..tool(
                    name,
                    Some(args),
                    Some((if failed { "exit 1" } else { "" }, failed)),
                )
            }
        }
        let script = ToolStep {
            calls: vec![
                call("read", &a, 0, false),
                call("edit", &b, 1, false),
                call("bash", &test, 2, true),
                call("bash", &test, 3, false),
            ],
            ..tool("codemode", None, Some(("done", false)))
        };

        assert_eq!(
            summarize(&[Step::Tool(script.clone())], false),
            "Read 1 file, edited 1 file and ran 2 commands"
        );
        assert_eq!(
            calls_summary(&script).as_deref(),
            Some("read 1 file, edited 1 file and ran 2 commands")
        );
        assert_eq!(said(&script), ("1 failed".to_owned(), Some(Tone::Danger)));
        assert_eq!(
            outcome_of(&script.calls[0]),
            None,
            "a nested call kept no output to count"
        );
        assert_eq!(
            said(&script.calls[2]),
            ("exit 1".to_owned(), Some(Tone::Danger))
        );
    }

    #[test]
    fn reading_a_skill_file_loads_a_skill_and_another_file_does_not() {
        let (skill, other) = (
            json(r#"{"path":"/home/me/.pi/agent/skills/tdd/SKILL.md"}"#),
            json(r#"{"path":"/w/SKILL.md.bak"}"#),
        );
        let steps = [
            Step::Tool(tool("read", Some(&skill), None)),
            Step::Tool(tool("read", Some(&other), None)),
        ];
        assert_eq!(summarize(&steps, false), "Loaded 1 skill and read 1 file");
        assert_eq!(skill_of(&steps[0]).as_deref(), Some("tdd"));
        assert_eq!(skill_of(&steps[1]), None);
    }

    #[test]
    fn a_summary_counts_each_thing_once_and_says_thinking_only_for_a_lone_thought() {
        let (a, b) = (json(r#"{"path":"a.ts"}"#), json(r#"{"path":"b.ts"}"#));
        let thought = Step::Thinking {
            key: "t".into(),
            text: "",
            streaming: true,
        };
        let steps = [
            thought.clone(),
            Step::Tool(tool("read", Some(&a), None)),
            Step::Tool(tool("read", Some(&a), None)),
            Step::Tool(tool("read", Some(&b), None)),
            Step::Tool(tool("grep", None, None)),
            Step::Tool(tool("deploy", None, None)),
        ];
        assert_eq!(
            summarize(&steps, true),
            "Thought, read 2 files, searched and used deploy"
        );
        assert_eq!(summarize(&[thought], true), "Thinking");
    }

    #[test]
    fn it_reads_node_jest_and_mocha_summaries() {
        assert_eq!(
            test_outcome(
                "ℹ tests 49\nℹ pass 48\nℹ fail 1\nℹ duration_ms 3112.5",
                "pnpm test"
            ),
            Some(TestOutcome {
                text: "48 passed · 1 failed · 3.1s".into(),
                passed: 48,
                failed: 1
            })
        );
        assert_eq!(
            test_outcome(
                "Tests:       2 failed, 47 passed, 49 total\nTime:        12.4 s",
                "npx jest"
            )
            .map(|outcome| outcome.text)
            .as_deref(),
            Some("47 passed · 2 failed · 12s")
        );
        assert_eq!(
            test_outcome("  12 passing (40ms)", "npx mocha")
                .map(|outcome| outcome.text)
                .as_deref(),
            Some("12 passed")
        );
        assert_eq!(test_outcome("3 passed the check", "ls"), None);
    }

    #[test]
    fn a_failed_runs_counts_are_shown_not_its_exit_code() {
        let args = json(r#"{"command":"node --test test/"}"#);
        let step = tool(
            "bash",
            Some(&args),
            Some(("ℹ pass 46\nℹ fail 2\n\nCommand exited with code 1", true)),
        );
        assert_eq!(
            said(&step),
            ("46 passed · 2 failed".into(), Some(Tone::Danger))
        );
    }

    #[test]
    fn a_call_says_what_it_returned_and_how_it_failed() {
        let edit = json(r#"{"edits":[{"oldText":"a","newText":"b\nc"}]}"#);
        let (path, none) = (json(r#"{"path":"a"}"#), json(r#"{}"#));
        assert_eq!(
            said(&tool("read", Some(&path), Some(("1\n2\n3", false)))),
            ("3 lines".into(), None)
        );
        assert_eq!(
            said(&tool("bash", Some(&none), Some(("", false)))),
            ("no output".into(), None)
        );
        let edited = outcome_of(&tool("edit", Some(&edit), Some(("ok", false)))).unwrap();
        assert_eq!(
            (edited.text.as_str(), edited.tone, edited.counts),
            ("+2 −1", Some(Tone::Ok), Some((2, 1)))
        );
        assert_eq!(
            said(&tool("bash", Some(&none), Some(("\nexit 1\nmore", true)))),
            ("exit 1".into(), Some(Tone::Danger))
        );
        assert_eq!(
            said(&tool(
                "bash",
                Some(&none),
                Some(("<harness>\n[error] Tool bash was aborted\n</harness>", true))
            )),
            ("stopped".into(), Some(Tone::Danger))
        );
        assert_eq!(
            said(&tool("grep", None, Some(("No matches found", false)))),
            ("no matches".into(), None)
        );
        assert_eq!(
            said(&tool("ls", None, Some(("a\nb", false)))),
            ("2 entries".into(), None)
        );
    }

    #[test]
    fn a_call_that_never_ran_says_so_and_a_long_failure_is_cut() {
        let mut step = tool("edit", None, None);
        step.status = StepStatus::Stopped;
        assert_eq!(outcome_of(&step).unwrap().text, "did not run");
        step.status = StepStatus::Running;
        assert_eq!(outcome_of(&step), None);

        let long = "x".repeat(60);
        let (text, _) = said(&tool("bash", None, Some((&long, true))));
        assert_eq!(text.chars().count(), 48);
        assert!(text.ends_with('…'));
    }

    #[test]
    fn the_time_is_the_earliest_reading_and_a_duration_that_is_no_number_shows_none() {
        let time = |text: &str| test_outcome(text, "pnpm test").map(|outcome| outcome.text);
        assert_eq!(
            time("ℹ pass 1\nTime: 9 s\nran in 3s").as_deref(),
            Some("1 passed · 9.0s"),
            "Time: comes before in"
        );
        assert_eq!(
            time("ℹ pass 1\nran in 3s, Time: 9 s").as_deref(),
            Some("1 passed · 3.0s")
        );
        assert_eq!(
            time("ℹ pass 5\nℹ duration_ms 1.2.3\nran in 4s").as_deref(),
            Some("5 passed"),
            "web does not fall back to another reading"
        );
    }

    #[test]
    fn a_read_that_returned_a_picture_says_so_not_how_many_lines_of_notice() {
        let path = json(r#"{"path":"a.png"}"#);
        let mut step = tool(
            "read",
            Some(&path),
            Some(("[info] Read image file.", false)),
        );
        step.result.as_mut().unwrap().images = 2;
        assert_eq!(said(&step), ("2 images".into(), None));
    }

    #[test]
    fn an_edit_counts_the_displayed_diff_and_falls_back_to_its_arguments() {
        let edit = json(r#"{"edits":[{"oldText":"same\nold\nsame","newText":"same\nnew\nsame"}]}"#);
        let mut step = tool("edit", Some(&edit), Some(("ok", false)));
        step.result.as_mut().unwrap().diff = Some(" 1 same\n-2 old\n+2 new\n 3 same");
        let outcome = outcome_of(&step).unwrap();
        assert_eq!(
            (outcome.text.as_str(), outcome.counts),
            ("+1 −1", Some((1, 1)))
        );

        step.result.as_mut().unwrap().diff = Some("unrecognized diff");
        let outcome = outcome_of(&step).unwrap();
        assert_eq!(
            (outcome.text.as_str(), outcome.counts),
            ("+3 −3", Some((3, 3)))
        );
    }

    fn with_images<'a>(id: &'a str, entry: u64, count: usize, args: Option<&'a Value>) -> Step<'a> {
        let mut step = tool("read", args, Some(("[info] Read image file.", false)));
        step.id = id;
        let result = step.result.as_mut().unwrap();
        result.entry = entry;
        result.images = count;
        Step::Tool(step)
    }

    #[test]
    fn a_groups_pictures_come_in_order_named_by_the_file_they_were_read_from() {
        let named = json(r#"{"path":"/tmp/aa/d-mixed.png"}"#);
        let pages = json(r#"{"path":"/tmp/aa/pages.pdf"}"#);
        let steps = [
            with_images("a", 7, 2, None),
            Step::Tool(tool("read", None, Some(("text", false)))),
            Step::Thinking {
                key: "t".into(),
                text: "",
                streaming: false,
            },
            with_images("c", 11, 1, None),
            with_images("d", 12, 1, Some(&named)),
            with_images("e", 13, 2, Some(&pages)),
        ];
        let said: Vec<_> = images_of(&steps)
            .into_iter()
            .map(|image| (image.entry, image.index, image.name))
            .collect();
        assert_eq!(
            said,
            [
                (7, 0, "read image 1".to_owned()),
                (7, 1, "read image 2".to_owned()),
                (11, 0, "read image 1".to_owned()),
                (12, 0, "d-mixed.png".to_owned()),
                (13, 0, "pages.pdf 1".to_owned()),
                (13, 1, "pages.pdf 2".to_owned()),
            ]
        );
        assert_eq!(images_of(&[]), [], "a group without pictures has no strip");
    }
}
