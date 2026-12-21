//! The native half of `web.tsx`: the header's terminal button and the Terminal page in the conversation's
//! place, with the folder's shells in tabs. The shells are the server's (`server.ts`); this half keeps a
//! Ghostty screen per tab it attached, fed by a reader thread (`link.rs`), drawn with Rune's `grid`.

mod keys;
mod link;
mod screen;

use std::collections::HashMap;

use pi_durable_agent_native_sdk::rune::{
    Cursor, El, Family, Icon, Ime, Key, KeyEvent, Latest, TextStyle, Tx, WakeKey, WheelEvent, col,
    el, grid, row, text,
};
use pi_durable_agent_native_sdk::rune_kit::ButtonVariant;
use pi_durable_agent_native_sdk::serde_json::{self, Value, json};
use pi_durable_agent_native_sdk::theme::{Theme, text as type_};
use pi_durable_agent_native_sdk::{
    Actions, Half, Host, StatusItem, alert, icon_button, text_button,
};
use serde::Deserialize;

use link::{Came, GONE, Link};
use screen::Screen;

/// Lucide's `square-terminal`, `plus` and `x`, as `lucide-react` 1.88.0 ships them (ISC, `LICENSE.lucide`).
static SQUARE_TERMINAL: Icon = Icon {
    name: "lucide-square-terminal",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="m7 11 2-2-2-2"/><path d="M11 13h4"/><rect width="18" height="18" x="3" y="3" rx="2" ry="2"/></g>"#,
};
static PLUS: Icon = Icon {
    name: "lucide-plus",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M5 12h14"/><path d="M12 5v14"/></g>"#,
};
static X: Icon = Icon {
    name: "lucide-x",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></g>"#,
};

const SCREEN: &str = "terminal-screen";
/// Room around the grid, as web's page pads xterm.
const PAD: f32 = 8.0;
/// While the page shows, the tabs are read this often (seconds), so a title follows what runs (web's 2 s).
const LIST_EVERY: f64 = 2.0;
const LISTING: WakeKey = WakeKey::new(0x7465_726d_696e_616c);
/// The terminal's own type, as web's `terminal-theme.ts` mirrors the Ghostty config: the Nerd Font when it is
/// installed, the app's JetBrains Mono otherwise. Ligatures off, so every glyph keeps its cell.
const FAMILY: &str =
    "JetBrainsMonoNL Nerd Font, JetBrainsMono Nerd Font, JetBrains Mono, Symbols Nerd Font Mono";
const SIZE: f32 = 14.5;
const WEIGHT: f32 = 300.0;

fn style() -> TextStyle {
    TextStyle::new(SIZE, WEIGHT)
        .lh((SIZE * 1.3).round())
        .family(Family::Named(FAMILY))
        .features("'calt' 0, 'liga' 0")
}

/// The cell: the face's advance (so the line's glyphs land on their columns) and its line height.
fn cell() -> (f32, f32) {
    let style = style();
    let advance = pi_durable_agent_native_sdk::rune::text::advance("MMMMMMMMMM", style) / 10.0;
    let width = if advance > 1.0 { advance } else { SIZE * 0.6 };
    (width, style.line_px())
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
struct Tab {
    id: u64,
    title: String,
    exited: bool,
}

/// The folder the tabs were read for, and what the server answered.
type Listing = (Option<String>, Result<Vec<Tab>, String>);

#[derive(Debug, Deserialize)]
struct Running {
    shell: String,
    foreground: String,
}

/// A tab this half attached to: its screen and the threads that talk to its shell.
struct Attached {
    screen: Screen,
    link: Link,
    /// `open` answered: the scrollback is on the screen.
    ready: bool,
    exited: bool,
    failed: Option<String>,
}

#[derive(Default)]
struct Panel {
    /// The folder whose tabs these are: another folder starts from nothing.
    cwd: Option<String>,
    revision: Option<u64>,
    tabs: Vec<Tab>,
    listed: Latest<Listing>,
    /// When the next read of the tabs is due while the page shows (`Tx::clock` seconds).
    list_at: f64,
    open: bool,
    active: Option<u64>,
    attached: HashMap<u64, Attached>,
    creating: bool,
    created: Latest<Result<u64, String>>,
    /// The answer to `state` before a tab closes: a program other than the shell asks first.
    asked: Latest<(u64, Result<Running, String>)>,
    confirm: Option<(u64, String)>,
    removed: Latest<(u64, Result<Value, String>)>,
    /// The grid's size in cells, as the page last measured it.
    fit: Option<(u16, u16)>,
    cell: Option<(f32, f32)>,
    focused: bool,
    wants_focus: bool,
}

impl Panel {
    fn screen(&mut self) -> Option<&mut Attached> {
        self.attached.get_mut(&self.active?)
    }
}

fn panel<S: Host>(s: &S) -> Option<&Panel> {
    s.store().get::<Panel>()
}

pub fn half<S: Host>() -> Half<S> {
    Half {
        status: vec![StatusItem {
            id: "terminal",
            slot: "header",
            order: 0,
            view: header::<S>,
        }],
        page: Some(page::<S>),
        poll: Some(poll::<S>),
        ime: Some(ime::<S>),
        ..Half::default()
    }
}

fn call(actions: &Actions, session: u64, name: &str, args: &Value) -> Result<Value, String> {
    actions.call("terminal", name, Some(session), args)
}

fn parse<T: for<'de> Deserialize<'de>>(
    name: &str,
    answer: Result<Value, String>,
) -> Result<T, String> {
    serde_json::from_value(answer?).map_err(|_| format!("the {name} answer is malformed"))
}

fn poll<S: Host>(s: &mut S, tx: &mut Tx) -> bool {
    let (session, cwd, revision) = (s.session(), s.cwd().map(str::to_owned), s.revision());
    let (actions, waker, theme) = (s.actions(), s.waker(), *s.theme());
    let held = s.store_mut().get_mut::<Panel>();
    if let Some(waker) = &waker {
        held.listed.set_waker(waker.clone());
        held.created.set_waker(waker.clone());
        held.asked.set_waker(waker.clone());
        held.removed.set_waker(waker.clone());
    }
    let mut changed = false;
    if held.cwd != cwd {
        // Another folder's shells: the threads of these stop, the server keeps the shells.
        *held = Panel {
            cwd: cwd.clone(),
            ..Panel::default()
        };
        changed = true;
    }
    let Some(session) = session else {
        return changed;
    };
    let cell = *held.cell.get_or_insert_with(cell);
    let due = held.open && tx.clock() >= held.list_at;
    if held.revision != Some(revision) || due {
        held.revision = Some(revision);
        held.list_at = tx.clock() + LIST_EVERY;
        let (for_cwd, actions) = (cwd.clone(), actions.clone());
        held.listed.request((), move |()| {
            (
                for_cwd,
                parse("list", call(&actions, session, "list", &Value::Null)),
            )
        });
    }
    if held.open {
        tx.wake_at_key(LISTING, held.list_at);
    }
    let mut failure = None;
    if let Some((for_cwd, answer)) = held.listed.take()
        && for_cwd == held.cwd
    {
        match answer {
            Ok(tabs) => {
                held.attached
                    .retain(|id, _| tabs.iter().any(|tab| tab.id == *id));
                if !held
                    .active
                    .is_some_and(|id| tabs.iter().any(|tab| tab.id == id))
                {
                    held.active = tabs.first().map(|tab| tab.id);
                }
                held.tabs = tabs;
                // Web's page: a folder with no tab gets its first when the page opens.
                if held.open && held.tabs.is_empty() && !held.creating {
                    create(held, &actions, session);
                }
            }
            Err(error) => failure = held.open.then_some(error),
        }
        changed = true;
    }
    if let Some(answer) = held.created.take() {
        held.creating = false;
        match answer {
            Ok(id) => {
                held.active = Some(id);
                held.tabs.push(Tab {
                    id,
                    title: String::new(),
                    exited: false,
                });
                held.wants_focus = true;
            }
            Err(error) => failure = Some(error),
        }
        changed = true;
    }
    if let Some((tab, answer)) = held.asked.take() {
        match answer {
            Ok(running) if running.foreground == running.shell => {
                remove(held, &actions, session, tab)
            }
            Ok(running) => held.confirm = Some((tab, running.foreground)),
            Err(error) if error.contains(GONE) => remove(held, &actions, session, tab),
            Err(error) => failure = Some(error),
        }
        changed = true;
    }
    if let Some((tab, answer)) = held.removed.take() {
        match answer {
            Ok(_) => forget(held, tab),
            Err(error) => failure = Some(error),
        }
        changed = true;
    }
    // The tab on screen is attached once the page has measured its room: the scrollback replays at the size
    // it is shown at, so its lines wrap where the shell wrapped them.
    if held.open
        && let Some(size) = held.fit
        && let Some(id) = held.active
        && !held.attached.contains_key(&id)
        && held.tabs.iter().any(|tab| tab.id == id && !tab.exited)
    {
        match Screen::new(size.0, size.1, cell) {
            Ok(screen) => {
                let link = Link::start(actions.clone(), session, id, size, waker.clone());
                held.attached.insert(
                    id,
                    Attached {
                        screen,
                        link,
                        ready: false,
                        exited: false,
                        failed: None,
                    },
                );
            }
            Err(error) => failure = Some(format!("the terminal could not start: {error:?}")),
        }
        changed = true;
    }
    let mut ended = None;
    for (id, tab) in &mut held.attached {
        for came in tab.link.take() {
            match came {
                Came::Opened(Ok(output)) => {
                    tab.screen.feed(output.data.as_bytes(), true);
                    tab.ready = true;
                    tab.exited = output.exited;
                    tab.failed = None;
                }
                Came::Opened(Err(error)) | Came::Failed(error) if error.contains(GONE) => {
                    tab.exited = true
                }
                Came::Opened(Err(error)) | Came::Failed(error) => tab.failed = Some(error),
                Came::Output(output) => {
                    let replies = tab.screen.feed(output.data.as_bytes(), false);
                    tab.link.write(replies);
                    tab.exited = output.exited;
                    tab.failed = None;
                }
            }
            changed = true;
        }
        if tab.exited && ended.is_none() {
            ended = Some(*id);
        }
    }
    // Web's rule: the folder's only tab goes with its shell, and the page with it.
    if let Some(id) = ended
        && held.tabs.len() == 1
        && held.tabs[0].id == id
    {
        remove(held, &actions, session, id);
    }
    if let Some(tab) = held.screen() {
        changed |= tab.screen.draw(&theme, style());
    }
    // Once the grid is drawn: a focus asked for before it exists goes nowhere.
    if held.wants_focus && held.screen().is_some_and(|tab| tab.ready) {
        held.wants_focus = false;
        tx.focus(SCREEN, false);
    }
    if let Some(error) = failure {
        s.notify(tx, error);
    }
    changed
}

fn create(held: &mut Panel, actions: &Actions, session: u64) {
    held.creating = true;
    let actions = actions.clone();
    held.created.request((), move |()| {
        parse("create", call(&actions, session, "create", &Value::Null))
    });
}

fn remove(held: &mut Panel, actions: &Actions, session: u64, tab: u64) {
    held.confirm = None;
    let actions = actions.clone();
    held.removed.request((), move |()| {
        (
            tab,
            call(&actions, session, "remove", &json!({ "tab": tab })),
        )
    });
}

/// Drops a removed tab: the page shows its neighbour, or closes with the last one, as web's does.
fn forget(held: &mut Panel, tab: u64) {
    let at = held.tabs.iter().position(|each| each.id == tab);
    held.tabs.retain(|each| each.id != tab);
    held.attached.remove(&tab);
    if held.active == Some(tab) {
        held.active = at
            .and_then(|at| held.tabs.get(at.min(held.tabs.len().saturating_sub(1))))
            .map(|each| each.id);
        held.wants_focus = true;
    }
    if held.tabs.is_empty() {
        held.open = false;
    }
}

fn with<S: Host>(s: &mut S, f: impl FnOnce(&mut Panel, &Actions, u64)) {
    let (actions, session) = (s.actions(), s.session());
    if let Some(session) = session {
        f(s.store_mut().get_mut::<Panel>(), &actions, session);
    }
}

/// The header's button: opens the page, or goes back to the conversation; the folder's tab count beside it.
fn header<S: Host>(s: &S, _: &mut Vec<El>) -> Option<El> {
    s.session()?;
    let t = s.theme();
    let held = panel(s);
    let open = held.is_some_and(|held| held.open);
    let count = held.map_or(0, |held| held.tabs.len());
    let button = icon_button::view(
        t,
        "terminal-open",
        "Terminal",
        &SQUARE_TERMINAL,
        icon_button::ICON,
        Some(open),
    )
    .on_press(|s: &mut S, tx: &mut Tx| {
        let held = s.store_mut().get_mut::<Panel>();
        held.open = !held.open;
        held.wants_focus = held.open;
        // Read the tabs now, not at the next tick.
        held.list_at = 0.0;
        tx.instant();
    });
    let badge = (count > 0).then(|| {
        text(count.to_string())
            .font(type_::META)
            .color(t.on_accent)
            .fill(t.accent)
            .radius(8.0)
            .px(4.0)
            .absolute(18.0, -4.0)
            .a11y_hidden()
    });
    Some(el().child(button).children(badge))
}

fn page<S: Host>(s: &S, _: &mut Vec<El>) -> Option<El> {
    let held = panel(s)?;
    if !held.open {
        return None;
    }
    let t = s.theme();
    let tab = held.active.and_then(|id| held.attached.get(&id));
    let listed = held
        .active
        .and_then(|id| held.tabs.iter().find(|each| each.id == id));
    let mut notes = Vec::new();
    if let Some((_, program)) = &held.confirm {
        notes.push(confirm::<S>(t, program));
    }
    if let Some(error) = tab.and_then(|tab| tab.failed.as_deref()) {
        notes.push(alert::view(t, error));
    }
    let stopped = tab.is_some_and(|tab| tab.exited) || listed.is_some_and(|tab| tab.exited);
    if stopped {
        notes.push(restart::<S>(t));
    }
    let shown = tab.filter(|tab| tab.ready && !stopped);
    let body = viewport::<S>(t, held, shown.map(|tab| &tab.screen));
    Some(
        col()
            .key("terminal-page")
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .fill(tab.map_or(t.sunken, |tab| tab.screen.background))
            .child(strip::<S>(t, held))
            .children(notes)
            .child(body),
    )
}

/// The tabs: each with what runs in it and its own close, then `+`.
fn strip<S: Host>(t: &Theme, held: &Panel) -> El {
    let tabs = held.tabs.iter().map(|tab| {
        let id = tab.id;
        let on = held.active == Some(id);
        let title = if tab.title.is_empty() {
            "shell"
        } else {
            &tab.title
        };
        row()
            .key(format!("terminal-tab/{id}"))
            .gap(2.0)
            .pl(10.0)
            .pr(2.0)
            .h(28.0)
            .center_y()
            .radius(6.0)
            .fill(if on { t.raised } else { t.panel })
            .role("tab")
            .label(title.to_owned())
            .on_press(move |s: &mut S, tx: &mut Tx| {
                let held = s.store_mut().get_mut::<Panel>();
                held.active = Some(id);
                held.confirm = None;
                held.wants_focus = true;
                tx.instant();
            })
            .child(
                text(title.to_owned())
                    .font(type_::META)
                    .color(if on { t.ink } else { t.muted })
                    .max_lines(1),
            )
            .child(
                icon_button::view(
                    t,
                    &format!("terminal-close/{id}"),
                    "Close tab",
                    &X,
                    icon_button::ICON_SM,
                    None,
                )
                .on_press(move |s: &mut S| close(s, id)),
            )
    });
    let plus = icon_button::view(
        t,
        "terminal-new",
        "New terminal",
        &PLUS,
        icon_button::ICON_SM,
        None,
    )
    .on_press(|s: &mut S| {
        with(s, |held, actions, session| {
            if !held.creating {
                create(held, actions, session);
            }
        });
    });
    row()
        .key("terminal-tabs")
        .role("tablist")
        .w_full()
        .gap(4.0)
        .px(8.0)
        .py(4.0)
        .center_y()
        .fill(t.panel)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.edge_soft)
        .children(tabs)
        .child(plus)
}

/// Close asks the shell what runs first: a program other than the shell gets a question (web's stop dialog).
fn close<S: Host>(s: &mut S, tab: u64) {
    with(s, |held, actions, session| {
        let actions = actions.clone();
        held.asked.request((), move |()| {
            (
                tab,
                parse(
                    "state",
                    call(&actions, session, "state", &json!({ "tab": tab })),
                ),
            )
        });
    });
}

fn confirm<S: Host>(t: &Theme, program: &str) -> El {
    row()
        .key("terminal-confirm")
        .role("alertdialog")
        .w_full()
        .gap(8.0)
        .px(12.0)
        .py(6.0)
        .center_y()
        .fill(t.warn.alpha(0.1))
        .child(
            text(format!("{program} is running. Close the tab anyway?"))
                .font(type_::META)
                .color(t.warn)
                .grow(1.0),
        )
        .child(
            text_button::destructive(t, "Close")
                .build(t.kit())
                .key("terminal-confirm-close")
                .on_press(|s: &mut S| {
                    with(s, |held, actions, session| {
                        if let Some((tab, _)) = held.confirm.take() {
                            remove(held, actions, session, tab);
                        }
                    });
                }),
        )
        .child(
            text_button::plain("Cancel", ButtonVariant::Ghost)
                .build(t.kit())
                .key("terminal-confirm-cancel")
                .on_press(|s: &mut S, tx: &mut Tx| {
                    let held = s.store_mut().get_mut::<Panel>();
                    held.confirm = None;
                    tx.focus(SCREEN, false);
                }),
        )
}

/// A stopped shell keeps its tab until a new one is asked for (web's "Start a new shell").
fn restart<S: Host>(t: &Theme) -> El {
    row()
        .key("terminal-stopped")
        .w_full()
        .gap(8.0)
        .px(12.0)
        .py(6.0)
        .center_y()
        .child(
            text("The shell stopped.")
                .font(type_::META)
                .color(t.muted)
                .grow(1.0),
        )
        .child(
            text_button::primary(t, "Start a new shell")
                .build(t.kit())
                .key("terminal-restart")
                .on_press(|s: &mut S| {
                    let held = s.store_mut().get_mut::<Panel>();
                    if let Some(id) = held.active {
                        // A new `open` starts a new shell in the tab.
                        held.attached.remove(&id);
                        for tab in held.tabs.iter_mut().filter(|tab| tab.id == id) {
                            tab.exited = false;
                        }
                        held.wants_focus = true;
                    }
                }),
        )
}

/// The page's room, measured even before a screen is attached; the grid, and the input method's caret on the
/// cursor while the screen has the keyboard.
fn viewport<S: Host>(t: &Theme, held: &Panel, screen: Option<&Screen>) -> El {
    let (cell_w, cell_h) = held.cell.unwrap_or_else(cell);
    let drawn = screen.map(|screen| {
        let mut drawn = grid(screen.cols, cell_w, cell_h, screen.rows.clone())
            .key(SCREEN)
            .focusable(true)
            .no_focus_ring()
            .label("Terminal")
            .color(t.ink)
            .on_focus_change(|s: &mut S, focused: bool, _: &mut Tx| {
                s.store_mut().get_mut::<Panel>().focused = focused;
            })
            .on_key(key::<S>);
        if let Some((x, y)) = screen.cursor {
            // The caret a screen reader and the input method follow; the block is drawn into the row.
            drawn = drawn.grid_caret(x, y);
        }
        let caret = screen.cursor.filter(|_| held.focused).map(|(x, y)| {
            el().key("terminal-ime")
                .absolute(f32::from(x) * cell_w, f32::from(y) * cell_h)
                .size(cell_w, cell_h)
                .a11y_hidden()
                .ime_cursor()
        });
        el().child(drawn).children(caret)
    });
    el().key("terminal-viewport")
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .padding(PAD)
        .cursor(Cursor::Text)
        .on_layout_tx(move |s: &mut S, rect: [f32; 4], _: &mut Tx| {
            fit(s, rect, (cell_w, cell_h));
        })
        .on_wheel(move |s: &mut S, ev: WheelEvent, tx: &mut Tx| {
            let held = s.store_mut().get_mut::<Panel>();
            if let Some(tab) = held.screen() {
                let arrows = tab.screen.wheel(ev.dy, cell_h);
                tab.link.write(arrows);
            }
            tx.instant();
            true
        })
        .on_press(|_: &mut S, tx: &mut Tx| tx.focus(SCREEN, false))
        .children(drawn)
}

/// The page's room in cells: the shell and the screen take it when it changes.
fn fit<S: Host>(s: &mut S, [_, _, w, h]: [f32; 4], cell: (f32, f32)) {
    let cols = ((w - PAD * 2.0) / cell.0).floor().clamp(2.0, 500.0) as u16;
    let lines = ((h - PAD * 2.0) / cell.1).floor().clamp(2.0, 500.0) as u16;
    let held = s.store_mut().get_mut::<Panel>();
    if held.fit == Some((cols, lines)) {
        return;
    }
    held.fit = Some((cols, lines));
    for tab in held.attached.values_mut() {
        tab.screen.resize(cols, lines, cell);
        tab.link.resize(cols, lines);
    }
}

fn key<S: Host>(s: &mut S, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let theme = *s.theme();
    let m = ev.mods;
    let paste = ev.key == Key::Command('v')
        && if cfg!(target_os = "macos") {
            m.cmd && !m.shift
        } else {
            m.ctrl && m.shift
        };
    if paste {
        tx.read_clipboard(|s: &mut S, content, _| {
            let theme = *s.theme();
            if let Some(tab) = s.store_mut().get_mut::<Panel>().screen() {
                let bytes = tab.screen.paste(content.text());
                tab.link.write(bytes);
                tab.screen.draw(&theme, style());
            }
        });
        return true;
    }
    let Some(press) = keys::press(ev) else {
        return false;
    };
    let Some(tab) = s.store_mut().get_mut::<Panel>().screen() else {
        return false;
    };
    let bytes = tab.screen.key(&press);
    tab.link.write(bytes);
    tab.screen.draw(&theme, style());
    tx.instant();
    true
}

/// What the input method composed goes to the shell as typed; a multi-line commit (dictation) as a paste.
fn ime<S: Host>(s: &mut S, ime: &Ime, _: &mut Tx) -> bool {
    let held = s.store_mut().get_mut::<Panel>();
    if !held.focused {
        return false;
    }
    let Some(tab) = held.screen() else {
        return false;
    };
    match ime {
        Ime::Commit(committed) if committed.contains(['\n', '\r']) => {
            let bytes = tab.screen.paste(committed);
            tab.link.write(bytes);
            true
        }
        Ime::Commit(committed) => {
            tab.link.write(committed.clone());
            true
        }
        Ime::Preedit(..) => true,
        _ => false,
    }
}
