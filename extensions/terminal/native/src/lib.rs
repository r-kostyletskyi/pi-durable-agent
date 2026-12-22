//! The native half of `web.tsx`: the header's terminal button and the Terminal page in the conversation's
//! place, with the folder's shells in tabs. The shells are the server's (`server.ts`); this half keeps a
//! Ghostty screen per tab it attached, fed by a reader thread (`link.rs`), drawn with Rune's `grid`.

mod keys;
mod link;
mod page;
mod places;
mod screen;

use std::collections::HashMap;

use libghostty_vt::key::Mods as GMods;
use libghostty_vt::mouse;
use libghostty_vt::terminal::CursorStyle;
use pi_durable_agent_native_sdk::rune::{
    Cursor, Drag, El, Family, Icon, Ime, Key, KeyEvent, Latest, Mods, Phase, PhysicalKeyCode,
    PointerButton, TextEdit, TextStyle, Tx, WakeKey, WheelEvent, col, el, grid, icon, row, text,
    text_input,
};
use pi_durable_agent_native_sdk::rune_kit::ButtonVariant;
use pi_durable_agent_native_sdk::serde_json::{self, Value, json};
use pi_durable_agent_native_sdk::theme::{Theme, text as type_};
use pi_durable_agent_native_sdk::{
    Actions, Command, FolderItem, FolderMenuItem, Half, HomeSection, Host, PageCx, SessionMenuItem,
    StatusItem, alert, format, icon_button, text_button,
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
/// Lucide's `chevron-up` and `chevron-down` (ISC, `LICENSE.lucide`).
static CHEVRON_UP: Icon = Icon {
    name: "lucide-chevron-up",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="m18 15-6-6-6 6"/></g>"#,
};
static CHEVRON_DOWN: Icon = Icon {
    name: "lucide-chevron-down",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="m6 9 6 6 6-6"/></g>"#,
};
static X: Icon = Icon {
    name: "lucide-x",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></g>"#,
};

/// The screen keeps every key but a shortcut's prefix and the key after it: its key starts with the SDK's `OWN_KEYS`.
const SCREEN: &str = "own-keys/terminal-screen";
const FIND: &str = "terminal-find";
/// Room around the grid, as web's page pads xterm.
const PAD: f32 = 8.0;
/// How thick a bar or an underline cursor is drawn.
const CARET: f32 = 2.0;
/// While the page shows, the tabs are read this often (seconds), so a title follows what runs (web's 2 s).
const LIST_EVERY: f64 = 2.0;
const LISTING: WakeKey = WakeKey::new(0x7465_726d_696e_616c);
/// The terminal's own type, as web's `terminal-theme.ts` mirrors the Ghostty config: the Nerd Font when it is
/// installed, the app's JetBrains Mono otherwise. Ligatures off, so every glyph keeps its cell.
const FAMILY: &str =
    "JetBrainsMonoNL Nerd Font, JetBrainsMono Nerd Font, JetBrains Mono, Symbols Nerd Font";
/// The icons a prompt, lazygit or nvim draw (Private Use Area) for a device without a Nerd Font installed: iOS
/// sees only its system fonts. Rune parses it only once a shaped line holds such a codepoint (`LICENSE.nerd-fonts`).
static SYMBOLS: [&[u8]; 1] = [include_bytes!("../../assets/SymbolsNerdFont-Regular.ttf")];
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
    /// The size the shell has, as the server said last: another device's page may have resized it.
    size: Option<(u16, u16)>,
    exited: bool,
    failed: Option<String>,
}

#[derive(Default)]
struct Panel {
    /// The folder whose tabs these are: another folder starts from nothing.
    cwd: Option<String>,
    /// The session the page is open in: another session opens on its conversation, as web's page does.
    session: Option<u64>,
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
    /// The find bar is open, looking for `query`.
    finding: bool,
    query: TextEdit,
    /// The key row's Ctrl, held for the next key.
    ctrl: bool,
    /// The window was in front at the last poll.
    front: bool,
}

impl Panel {
    fn screen(&mut self) -> Option<&mut Attached> {
        self.attached.get_mut(&self.active?)
    }

    /// The shell takes this page's size back when it is typed into or pressed, after another device's page
    /// resized it: the one in use wins, as a page that attaches does.
    fn claim(&mut self) {
        let Some(fit) = self.fit else {
            return;
        };
        if let Some(tab) = self.screen()
            && tab.ready
            && tab.size.is_some_and(|size| size != fit)
        {
            tab.link.resize(fit.0, fit.1);
            tab.size = Some(fit);
        }
    }
}

fn panel<S: Host>(s: &S) -> Option<&Panel> {
    s.store().get::<Panel>()
}

/// A held key repeats instead of opening macOS's accent popup, as in Ghostty and kitty. App-wide: the composer
/// repeats too. A registered default, not written to the user's preferences, so their own setting still wins.
#[cfg(target_os = "macos")]
fn repeat_held_keys() {
    use rune_objc::foundation::{NSDictionary, NSNumber, NSUserDefaults};
    use rune_objc::{NSString, autoreleasepool};
    autoreleasepool(|| {
        let key = NSString::from_str("ApplePressAndHoldEnabled");
        let no = NSNumber::new_bool(false);
        // SAFETY: one non-null `NSString *` key and one non-null `NSNumber *` value.
        let values = unsafe {
            NSDictionary::from_pairs(&[key.as_objc_ptr()], &[no.as_objc_ptr().cast_const()])
        };
        // SAFETY: a property-list dictionary: an `NSString` key and an `NSNumber` (Boolean) value.
        unsafe { NSUserDefaults::standard_user_defaults().register_defaults(&values) };
    });
}

pub fn half<S: Host>() -> Half<S> {
    // `half` runs once, as the app's state is made, before the window takes a key.
    #[cfg(target_os = "macos")]
    repeat_held_keys();
    pi_durable_agent_native_sdk::rune::text::register_lazy_pua_fonts(&SYMBOLS);
    Half {
        status: vec![StatusItem {
            id: "terminal",
            slot: "header",
            order: 0,
            view: page::header::<S>,
        }],
        page: Some(page::page::<S>),
        poll: Some(poll::<S>),
        ime: Some(ime::<S>),
        commands: vec![Command {
            id: "extension.terminal.open",
            run: page::toggle::<S>,
        }],
        folder_items: vec![FolderItem {
            id: "terminals",
            view: places::folder_item::<S>,
            version: places::folder_version::<S>,
        }],
        folder_menu: vec![FolderMenuItem {
            id: "new-terminal",
            label: "New terminal",
            icon: &SQUARE_TERMINAL,
            run: places::new_in_folder::<S>,
        }],
        session_menu: vec![SessionMenuItem {
            id: "new-terminal",
            label: |_| "New terminal".to_owned(),
            icon: |_| &SQUARE_TERMINAL,
            run: places::new_in_session::<S>,
            submenu: None,
        }],
        home: vec![HomeSection {
            id: "terminals",
            view: places::home::<S>,
        }],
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
    let mut changed = places::poll(s, tx);
    let (session, cwd, revision) = (s.session(), s.cwd().map(str::to_owned), s.revision());
    // A page asked for from a list or a menu opens once its folder's session is the open one.
    let places = s.store_mut().get_mut::<places::Places>();
    let intent = places
        .intent
        .take_if(|(folder, _)| cwd.as_deref() == Some(folder.as_str()));
    // The tab this folder showed last, on this device: the page comes back to it, as web's does.
    let last = cwd.as_ref().and_then(|cwd| places.last.get(cwd).copied());
    if intent.is_some() {
        s.bring_page("terminal");
    }
    let in_front = s.front_page() == Some("terminal");
    let (actions, waker, theme) = (s.actions(), s.waker(), *s.theme());
    let front = s.window_focused();
    let held = s.store_mut().get_mut::<Panel>();
    if let Some(waker) = &waker {
        held.listed.set_waker(waker.clone());
        held.created.set_waker(waker.clone());
        held.asked.set_waker(waker.clone());
        held.removed.set_waker(waker.clone());
    }
    if held.cwd != cwd || held.session != session {
        // Another folder's shells, or another session: the threads of these stop, the server keeps the shells.
        *held = Panel {
            cwd: cwd.clone(),
            session,
            ..Panel::default()
        };
        changed = true;
    }
    // Coming back to the front is using this device, as a key is: a phone may have resized the shell meanwhile.
    if front && !held.front {
        held.claim();
    }
    held.front = front;
    // Another page came to the front: this one closes, so closing that one shows the conversation.
    if held.open && !in_front {
        held.open = false;
        changed = true;
    }
    let Some(session) = session else {
        return changed;
    };
    if let Some((_, tab)) = intent {
        held.open = true;
        held.wants_focus = true;
        held.list_at = 0.0;
        match tab {
            Some(id) => held.active = Some(id),
            None if !held.creating => create(held, &actions, session),
            None => {}
        }
        changed = true;
    }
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
                let listed = |id: &u64| tabs.iter().any(|tab| tab.id == *id);
                if !held.active.is_some_and(|id| listed(&id)) {
                    held.active = last
                        .filter(listed)
                        .or_else(|| tabs.first().map(|tab| tab.id));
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
    // Web mounts only the tab on screen: a tab shown again attaches afresh, so the shell takes this page's size
    // and a full-screen program redraws for it, though another device's page resized it meanwhile.
    let shown = held.active.filter(|_| held.open);
    held.attached.retain(|id, _| Some(*id) == shown);
    // The tab on screen is attached once the page has measured its room: the scrollback replays at the size
    // it is shown at, so its lines wrap where the shell wrapped them.
    if held.open
        && let Some(size) = held.fit
        && let Some(id) = held.active
        && !held.attached.contains_key(&id)
        && held.tabs.iter().any(|tab| tab.id == id && !tab.exited)
    {
        // Measured here, not on every poll: it looks the terminal's font up, which a page never opened does not need.
        let cell = *held.cell.get_or_insert_with(cell);
        match Screen::new(size.0, size.1, cell) {
            Ok(screen) => {
                let link = Link::start(actions.clone(), session, id, size, waker.clone());
                held.attached.insert(
                    id,
                    Attached {
                        screen,
                        link,
                        ready: false,
                        size: None,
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
    let mut opened = false;
    for (id, tab) in &mut held.attached {
        for came in tab.link.take() {
            match came {
                Came::Opened(Ok(output)) => {
                    tab.size = output.size();
                    tab.screen.feed(output.data.as_bytes(), true);
                    tab.ready = true;
                    tab.exited = output.exited;
                    tab.failed = None;
                    opened = true;
                }
                Came::Opened(Err(error)) | Came::Failed(error) if error.contains(GONE) => {
                    tab.exited = true
                }
                Came::Opened(Err(error)) | Came::Failed(error) => tab.failed = Some(error),
                Came::Output(output) => {
                    tab.size = output.size().or(tab.size);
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
    // Web's check after `open`: the page may have been measured again while it was on its way, and a resize sent
    // then can reach the server before it, so the shell has the size `open` carried.
    if opened {
        held.claim();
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
    let shown = held.active.filter(|_| held.open).zip(cwd);
    // Once the grid is drawn: a focus asked for before it exists goes nowhere.
    if held.wants_focus && held.screen().is_some_and(|tab| tab.ready) {
        held.wants_focus = false;
        tx.focus(SCREEN, false);
    }
    if let Some((id, cwd)) = shown {
        s.store_mut()
            .get_mut::<places::Places>()
            .last
            .insert(cwd, id);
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

/// What the input method composed goes to the shell as typed; a multi-line commit (dictation) as a paste.
fn ime<S: Host>(s: &mut S, ime: &Ime, _: &mut Tx) -> bool {
    let held = s.store_mut().get_mut::<Panel>();
    if !held.focused {
        return false;
    }
    if matches!(ime, Ime::Commit(_)) {
        held.claim();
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
