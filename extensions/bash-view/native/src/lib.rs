//! The native half of `web.tsx` and `details.tsx`: a `bash` call's command as written, laid out, or as panels, as
//! the Extensions dialog's page chose for every step. What the layout and the panels hold is the server half's
//! `view` action, the same `shared/view.ts` web draws from, read once per command and kept.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender, channel};

use pi_durable_agent_native_sdk::code::{self, Embedded, byte_of_utf16};
use pi_durable_agent_native_sdk::rune::{Color, El, Icon, Tx, col, icon, row, text};
use pi_durable_agent_native_sdk::rune_kit::SegmentedControl;
use pi_durable_agent_native_sdk::serde_json::{self, Value, json};
use pi_durable_agent_native_sdk::theme::{Theme, text as type_};
use pi_durable_agent_native_sdk::{DetailsCx, Half, Host, ToolCx, ToolView};
use serde::Deserialize;

const FOLDER: &str = "bash-view";
const MODE: &str = "extension.bash-view.mode";
/// Web's `ml-5` a level, three levels at most.
const INDENT: f32 = 20.0;

// Lucide's icons the panels name, as `lucide-react` 1.88.0 ships them (ISC, `LICENSE.lucide`).
static GIT_BRANCH: Icon = Icon {
    name: "lucide-git-branch",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M15 6a9 9 0 0 0-9 9V3"/><circle cx="18" cy="6" r="3"/><circle cx="6" cy="18" r="3"/></g>"#,
};
static PACKAGE: Icon = Icon {
    name: "lucide-package",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M11 21.73a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73z"/><path d="M12 22V12"/><polyline points="3.29 7 12 12 20.71 7"/><path d="m7.5 4.27 9 5.15"/></g>"#,
};
static PLAY: Icon = Icon {
    name: "lucide-play",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z"/></g>"#,
};
static CONTAINER: Icon = Icon {
    name: "lucide-container",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M22 7.7c0-.6-.4-1.2-.8-1.5l-6.3-3.9a1.72 1.72 0 0 0-1.7 0l-10.3 6c-.5.2-.9.8-.9 1.4v6.6c0 .5.4 1.2.8 1.5l6.3 3.9a1.72 1.72 0 0 0 1.7 0l10.3-6c.5-.3.9-1 .9-1.5Z"/><path d="M10 21.9V14L2.1 9.1"/><path d="m10 14 11.9-6.9"/><path d="M14 19.8v-8.1"/><path d="M18 17.5V9.4"/></g>"#,
};
static FOLDER_OPEN: Icon = Icon {
    name: "lucide-folder-open",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2"/></g>"#,
};
static FOLDER_ICON: Icon = Icon {
    name: "lucide-folder",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/></g>"#,
};
static FOLDER_PLUS: Icon = Icon {
    name: "lucide-folder-plus",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M12 10v6"/><path d="M9 13h6"/><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/></g>"#,
};
static FILE_PLUS: Icon = Icon {
    name: "lucide-file-plus",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z"/><path d="M14 2v5a1 1 0 0 0 1 1h5"/><path d="M9 15h6"/><path d="M12 18v-6"/></g>"#,
};
static COPY: Icon = Icon {
    name: "lucide-copy",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/></g>"#,
};
static MOVE_RIGHT: Icon = Icon {
    name: "lucide-move-right",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="m18 8 4 4-4 4"/><path d="M2 12h20"/></g>"#,
};
static FILE_TEXT: Icon = Icon {
    name: "lucide-file-text",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z"/><path d="M14 2v5a1 1 0 0 0 1 1h5"/><path d="M10 9H8"/><path d="M16 13H8"/><path d="M16 17H8"/></g>"#,
};
static BRACES: Icon = Icon {
    name: "lucide-braces",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M8 3H7a2 2 0 0 0-2 2v5a2 2 0 0 1-2 2 2 2 0 0 1 2 2v5c0 1.1.9 2 2 2h1"/><path d="M16 21h1a2 2 0 0 0 2-2v-5c0-1.1.9-2 2-2a2 2 0 0 1-2-2V5a2 2 0 0 0-2-2h-1"/></g>"#,
};
static SEARCH: Icon = Icon {
    name: "lucide-search",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="m21 21-4.34-4.34"/><circle cx="11" cy="11" r="8"/></g>"#,
};
static GLOBE: Icon = Icon {
    name: "lucide-globe",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><circle cx="12" cy="12" r="10"/><path d="M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20"/><path d="M2 12h20"/></g>"#,
};
static TRASH_2: Icon = Icon {
    name: "lucide-trash-2",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M10 11v6"/><path d="M14 11v6"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M3 6h18"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/></g>"#,
};
static MESSAGE_SQUARE: Icon = Icon {
    name: "lucide-message-square",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M22 17a2 2 0 0 1-2 2H6.828a2 2 0 0 0-1.414.586l-2.202 2.202A.71.71 0 0 1 2 21.286V5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2z"/></g>"#,
};
static TIMER: Icon = Icon {
    name: "lucide-timer",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><line x1="10" x2="14" y1="2" y2="2"/><line x1="12" x2="15" y1="14" y2="11"/><circle cx="12" cy="14" r="8"/></g>"#,
};
static LOG_OUT: Icon = Icon {
    name: "lucide-log-out",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="m16 17 5-5-5-5"/><path d="M21 12H9"/><path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"/></g>"#,
};
static TERMINAL: Icon = Icon {
    name: "lucide-terminal",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M12 19h8"/><path d="m4 17 6-6-6-6"/></g>"#,
};
static EQUAL: Icon = Icon {
    name: "lucide-equal",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><line x1="5" x2="19" y1="9" y2="9"/><line x1="5" x2="19" y1="15" y2="15"/></g>"#,
};
static CORNER_DOWN_RIGHT: Icon = Icon {
    name: "lucide-corner-down-right",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="m15 10 5 5-5 5"/><path d="M4 4v7a4 4 0 0 0 4 4h12"/></g>"#,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mode {
    Raw,
    #[default]
    Formatted,
    Panels,
}

const MODES: [(Mode, &str, &str); 3] = [
    (Mode::Raw, "raw", "Raw"),
    (Mode::Formatted, "formatted", "Formatted"),
    (Mode::Panels, "panels", "Panels"),
];

#[derive(Clone, Debug, Deserialize)]
struct Look {
    icon: String,
    tone: String,
}

#[derive(Clone, Debug, Deserialize)]
struct Join {
    words: String,
    depth: usize,
}

/// Interpreter code in a text, in UTF-16 code units, as the server's JavaScript counts them.
#[derive(Clone, Debug, Deserialize)]
struct Inner {
    pos: usize,
    end: usize,
    lang: String,
}

/// `inner` in `text`'s bytes, for the highlighter.
fn bytes(text: &str, inner: &[Inner]) -> Vec<Embedded> {
    inner
        .iter()
        .map(|each| Embedded {
            range: byte_of_utf16(text, each.pos)..byte_of_utf16(text, each.end),
            lang: each.lang.clone(),
        })
        .collect()
}

#[derive(Clone, Debug, Deserialize)]
struct Embeds {
    raw: Vec<Inner>,
    formatted: Vec<Inner>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Row {
    Comment {
        text: String,
    },
    Code {
        text: String,
        embedded: Vec<Inner>,
    },
    Command {
        text: String,
        embedded: Vec<Inner>,
        depth: usize,
        look: Look,
        redirects: Vec<String>,
        join: Option<Join>,
    },
}

#[derive(Clone, Debug, Deserialize)]
struct CommandView {
    formatted: String,
    embedded: Embeds,
    panels: Option<Vec<Row>>,
}

struct Views {
    mode: Option<Mode>,
    /// The answers by command; a command whose answer failed shows as written.
    views: HashMap<String, CommandView>,
    asked: HashSet<String>,
    /// Commands a view drew and found no answer for: the next poll asks for them. A view cannot start work.
    wanted: RefCell<Vec<String>>,
    sender: Sender<(String, Option<CommandView>)>,
    answers: Receiver<(String, Option<CommandView>)>,
}

impl Default for Views {
    fn default() -> Self {
        let (sender, answers) = channel();
        Self {
            mode: None,
            views: HashMap::new(),
            asked: HashSet::new(),
            wanted: RefCell::new(Vec::new()),
            sender,
            answers,
        }
    }
}

fn mode_of(s: &impl Host) -> Mode {
    s.store()
        .get::<Views>()
        .and_then(|held| held.mode)
        .unwrap_or_default()
}

fn poll<S: Host>(s: &mut S, _: &mut Tx) -> bool {
    let saved = s.pref(MODE);
    let (actions, waker) = (s.actions(), s.waker());
    let held = s.store_mut().get_mut::<Views>();
    if held.mode.is_none() {
        held.mode = Some(
            MODES
                .iter()
                .find(|(_, name, _)| saved.as_deref() == Some(*name))
                .map_or(Mode::default(), |(mode, ..)| *mode),
        );
    }
    let wanted: Vec<String> = held.wanted.borrow_mut().drain(..).collect();
    for command in wanted {
        if !held.asked.insert(command.clone()) {
            continue;
        }
        let (actions, sender, waker) = (actions.clone(), held.sender.clone(), waker.clone());
        std::thread::spawn(move || {
            let view = actions
                .call(FOLDER, "view", None, &json!({ "command": command }))
                .ok()
                .and_then(|answer| serde_json::from_value(answer).ok());
            let _ = sender.send((command, view));
            if let Some(waker) = waker {
                waker();
            }
        });
    }
    let mut changed = false;
    while let Ok((command, view)) = held.answers.try_recv() {
        if let Some(view) = view {
            held.views.insert(command, view);
            changed = true;
        }
    }
    changed
}

fn look(t: &Theme, look: &Look) -> (&'static Icon, Color) {
    let glyph = match look.icon.as_str() {
        "git-branch" => &GIT_BRANCH,
        "package" => &PACKAGE,
        "play" => &PLAY,
        "container" => &CONTAINER,
        "folder-open" => &FOLDER_OPEN,
        "folder" => &FOLDER_ICON,
        "folder-plus" => &FOLDER_PLUS,
        "file-plus" => &FILE_PLUS,
        "copy" => &COPY,
        "move-right" => &MOVE_RIGHT,
        "file-text" => &FILE_TEXT,
        "braces" => &BRACES,
        "search" => &SEARCH,
        "globe" => &GLOBE,
        "trash-2" => &TRASH_2,
        "message-square" => &MESSAGE_SQUARE,
        "timer" => &TIMER,
        "log-out" => &LOG_OUT,
        "equal" => &EQUAL,
        _ => &TERMINAL,
    };
    let tone = match look.tone.as_str() {
        "command-git" => t.command_git,
        "command-package" => t.command_package,
        "command-run" => t.command_run,
        "command-files" => t.command_files,
        "command-read" => t.command_read,
        "command-search" => t.command_search,
        "command-network" => t.command_network,
        "danger" => t.danger,
        _ => t.faint,
    };
    (glyph, tone)
}

/// A laid-out command in one frame, a row per command: the kind of program it runs as an icon, its redirects as
/// badges, and between two rows what joins them.
fn panels(t: &Theme, key: &str, rows: &[Row]) -> El {
    let code = |at: usize, words: &str, inner: &[Inner]| {
        code::view(
            t,
            &format!("{key}/panel/{at}"),
            words,
            "bash",
            &bytes(words, inner),
            true,
        )
        .min_w(0.0)
        .shrink()
    };
    let indent = |depth: usize| INDENT * depth.min(3) as f32;
    col()
        .w_full()
        .gap(4.0)
        .px(12.0)
        .py(10.0)
        .fill(t.sunken)
        .border(1.0, t.edge_soft)
        .children(rows.iter().enumerate().map(|(at, each)| match each {
            Row::Comment { text: words } => text(words.clone()).font(type_::CODE).color(t.faint),
            Row::Code {
                text: words,
                embedded,
            } => code(at, words, embedded),
            Row::Command {
                text: words,
                embedded,
                depth,
                look: kind,
                redirects,
                join,
            } => {
                let (glyph, tone) = look(t, kind);
                col()
                    .w_full()
                    .gap(4.0)
                    .child(
                        row()
                            .w_full()
                            .ml(indent(*depth))
                            .gap(8.0)
                            .items_start()
                            .child(icon(glyph, 14.0).color(tone).mt(2.0))
                            .child(
                                row()
                                    .grow(1.0)
                                    .min_w(0.0)
                                    .flex_wrap()
                                    .gap(8.0)
                                    .center_y()
                                    .child(code(at, words, embedded))
                                    .children(redirects.iter().map(|label| {
                                        row().h(20.0).px(8.0).center_y().border(1.0, t.edge).child(
                                            text(label.clone())
                                                .font(type_::CODE)
                                                .color(t.muted)
                                                .max_lines(1),
                                        )
                                    })),
                            ),
                    )
                    .children(join.as_ref().map(|join| {
                        row()
                            .ml(indent(join.depth))
                            .gap(4.0)
                            .center_y()
                            .child(icon(&CORNER_DOWN_RIGHT, 12.0).color(t.faint))
                            .child(text(join.words.clone()).font(type_::META).color(t.faint))
                    }))
            }
        }))
}

fn args<S: Host>(s: &S, cx: &ToolCx<'_>, args: &Value) -> Option<El> {
    let command = args.get("command")?.as_str()?;
    let t = s.theme();
    let held = s.store().get::<Views>()?;
    let view = held.views.get(command);
    if view.is_none() {
        held.wanted.borrow_mut().push(command.to_owned());
    }
    // The block web's `CommandCode` draws: what Copy copies is what it shows.
    let block = |words: &str, inner: &[Inner]| {
        let body = code::view(
            t,
            &format!("{}/bash", cx.key),
            words,
            "bash",
            &bytes(words, inner),
            false,
        );
        (cx.framed)("bash", words, body)
    };
    // Until the answer comes, and when it cannot, the command shows as written.
    Some(match (mode_of(s), view) {
        (_, None) => block(command, &[]),
        (Mode::Raw, Some(view)) => block(command, &view.embedded.raw),
        (
            Mode::Panels,
            Some(CommandView {
                panels: Some(rows), ..
            }),
        ) => panels(t, cx.key, rows),
        (_, Some(view)) => block(&view.formatted, &view.embedded.formatted),
    })
}

fn details<S: Host>(s: &S, _: &DetailsCx) -> El {
    let t = s.theme();
    let mode = mode_of(s);
    let selected = MODES
        .iter()
        .position(|(each, ..)| *each == mode)
        .unwrap_or(1);
    col()
        .w_full()
        .gap(12.0)
        .child(
            row()
                .gap(12.0)
                .center_y()
                .child(text("Command view").font(type_::UI).color(t.ink))
                .child(
                    SegmentedControl::new(&["Raw", "Formatted", "Panels"], Some(selected))
                        .key("bash-view-mode")
                        .label("Command view")
                        .fit()
                        .on_pick(|s: &mut S, index: usize, _: &mut Tx| {
                            if let Some((mode, name, _)) = MODES.get(index) {
                                s.set_pref(MODE, (*name).to_owned());
                                s.store_mut().get_mut::<Views>().mode = Some(*mode);
                            }
                        })
                        .build(t.kit()),
                ),
        )
        .child(
            text("How a bash step shows its command: as written, laid out one statement and chain part per line, or as a row per command with its icon. Saved on this device.")
                .font(type_::META)
                .color(t.faint)
                .wrap(),
        )
}

pub fn half<S: Host>() -> Half<S> {
    Half {
        tool_views: vec![ToolView {
            tool: "bash",
            args: args::<S>,
        }],
        details: Some(details::<S>),
        poll: Some(poll::<S>),
        ..Half::default()
    }
}
