//! What an open step shows: an edit's diff, a written or read file, or else its arguments and output
//! (web's `step-body.tsx`).

use pi_durable_agent_native_sdk::ToolCx;
use rune::{El, ScrollSpec, col, row, text};

use super::step_row;
use crate::step_summary::arg_of;
use crate::theme::{Theme, text as type_};
use crate::transcript::fold::{chevron, fold};
use crate::turns::{StepStatus, ToolStep};
use crate::ui::{code_block, diff};
use crate::{State, extensions};

/// A file's language, from its path's extension: the highlighter knows most by it (`ts`, `py`, `yml`, `sh`).
fn lang_of_path(path: Option<&str>) -> &str {
    let name = path.and_then(|path| path.rsplit('/').next()).unwrap_or("");
    match name.rfind('.') {
        Some(dot) if dot >= 1 => &name[dot + 1..],
        _ => "",
    }
}

/// Plain text in a block that scrolls past 288 pt: a call's arguments, its output, its error.
fn pre(t: &Theme, words: &str, danger: bool) -> El {
    col()
        .w_full()
        .max_h(288.0)
        .fill(t.sunken)
        .scroll(ScrollSpec::default())
        .child(
            text(words.to_owned())
                .font(type_::CODE)
                .color(if danger { t.danger } else { t.muted })
                .wrap_anywhere()
                .selectable(true)
                .w_full()
                .px(10.0)
                .py(8.0),
        )
}

fn args_text(tool: &ToolStep) -> String {
    match (tool.name, arg_of(tool.args, "command")) {
        ("bash", Some(command)) => format!("$ {command}"),
        _ => tool
            .args
            .and_then(|args| serde_json::to_string_pretty(args).ok())
            .unwrap_or_default(),
    }
}

/// A script's code under a line of its own that opens it.
fn script(s: &State, key: &str, code: El) -> El {
    let t = &s.theme;
    let key = format!("{key}/script");
    let open = s.opened.contains(&key);
    let header = row()
        .gap(6.0)
        .center_y()
        .hover_fill(t.raised.alpha(0.5))
        .child(chevron(open, 12.0, t.faint))
        .child(text("script").font(type_::CODE).color(t.muted));
    let (trigger, body) = fold(s, &key, "script", header, || code);
    col()
        .key(key.clone())
        .w_full()
        .gap(6.0)
        .child(trigger)
        .children(body)
}

pub fn view(s: &State, tool: &ToolStep) -> El {
    let t = &s.theme;
    let output = tool.result.map_or("", |result| result.text.trim());
    let path = arg_of(tool.args, "path");
    // A nested call's content is cut and its output gone: it shows as its arguments.
    let content = match tool.name {
        _ if tool.nested => None,
        "write" => arg_of(tool.args, "content"),
        "read" if !output.is_empty() => Some(output.to_owned()),
        _ => None,
    };
    let failed = tool.status == StepStatus::Error;
    let copy = format!("{}/copy", tool.key);

    if !failed
        && let Some((entry, diff_text)) = tool
            .result
            .and_then(|result| result.diff.map(|diff| (result.entry, diff)))
    {
        return diff::view(s, &tool.key, entry, diff_text, path.as_deref());
    }
    if !failed && let Some(content) = content {
        let lang = lang_of_path(path.as_deref());
        let title = path
            .as_deref()
            .unwrap_or(if lang.is_empty() { "text" } else { lang });
        return code_block::view(s, &copy, title, &content, lang);
    }
    // A native half's view of the arguments, else their JSON.
    let args_key = format!("{}/args", tool.key);
    let code_block = |code: &str, lang: &str| code_block::view(s, &args_key, lang, code, lang);
    let framed =
        |title: &str, code: &str, body: El| code_block::framed(s, &args_key, title, code, body);
    let drawn = extensions::tool_view(s, tool.name)
        .zip(tool.args)
        .and_then(|(view, args)| {
            (view.args)(
                s,
                &ToolCx {
                    key: &tool.key,
                    code_block: &code_block,
                    framed: &framed,
                },
                args,
            )
        });
    let arguments = args_text(tool);
    let drawn = drawn.or_else(|| (!arguments.is_empty()).then(|| pre(t, &arguments, false)));
    // A script's calls say what it did; the script itself folds away under them.
    let (calls, drawn) = if tool.calls.is_empty() {
        (None, drawn)
    } else {
        let last = tool.calls.len() - 1;
        let calls = col().w_full().children(
            tool.calls
                .iter()
                .enumerate()
                .map(|(at, call)| step_row::call_line(s, call, at == 0, at == last)),
        );
        (Some(calls), drawn.map(|drawn| script(s, &tool.key, drawn)))
    };
    col()
        .w_full()
        .gap(8.0)
        .children(calls)
        .children(drawn)
        .children((!output.is_empty()).then(|| pre(t, output, failed)))
        .children(tool.result.is_some_and(|result| result.truncated).then(|| {
            text("Output cut for the screen.")
                .font(type_::META)
                .color(t.faint)
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_is_the_extension_of_the_file_name() {
        assert_eq!(lang_of_path(Some("web/src/app.tsx")), "tsx");
        assert_eq!(lang_of_path(Some("/a.b/Makefile")), "");
        assert_eq!(lang_of_path(Some(".gitignore")), "");
        assert_eq!(lang_of_path(None), "");
    }
}
