//! The Terminal page: the tabs, the screen with its pointer and keys, the find bar, the stopped and closing
//! notes, and a phone's key row; and the header's button that opens it.

use super::*;

/// The header's button: opens the page, or goes back to the conversation; the folder's tab count beside it.
pub(crate) fn header<S: Host>(s: &S, _: &mut Vec<El>) -> Option<El> {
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
    .on_press(toggle::<S>);
    let badge = (count > 0).then(|| {
        // META's line is 18 tall: as wide at least, and half of it round, so one digit is a circle.
        el().min_w(18.0)
            .h(18.0)
            .px(4.0)
            .center()
            .fill(t.accent)
            .radius(9.0)
            .absolute(18.0, -4.0)
            .a11y_hidden()
            .child(text(count.to_string()).font(type_::META).color(t.on_accent))
    });
    Some(el().child(button).children(badge))
}

/// Opens the page, or goes back to the conversation: the header's button and the shortcut's command.
pub(crate) fn toggle<S: Host>(s: &mut S, tx: &mut Tx) {
    if s.session().is_none() {
        return;
    }
    let shown = s.front_page() == Some("terminal") && panel(s).is_some_and(|held| held.open);
    if !shown {
        s.bring_page("terminal");
    }
    let held = s.store_mut().get_mut::<Panel>();
    held.open = !shown;
    held.wants_focus = held.open;
    // Read the tabs now, not at the next tick.
    held.list_at = 0.0;
    tx.instant();
}

pub(crate) fn page<S: Host>(s: &S, cx: &PageCx, _: &mut Vec<El>) -> Option<El> {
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
            .children(
                held.finding
                    .then(|| find_bar::<S>(t, held, shown.map(|tab| &tab.screen))),
            )
            .children(notes)
            .child(body)
            .children((cx.touch && shown.is_some()).then(|| key_row::<S>(t, held.ctrl))),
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
            .on_key(key::<S>)
            .on_drag(drag::<S>)
            .pointer_buttons([PointerButton::Middle]);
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
        // A bar or an underline cursor (vim's insert and replace modes) is drawn over the cell, not into it.
        let line = screen.cursor.and_then(|(x, y)| {
            let (left, top) = (f32::from(x) * cell_w, f32::from(y) * cell_h);
            let at = match screen.shape {
                CursorStyle::Bar => el().absolute(left, top).size(CARET, cell_h),
                CursorStyle::Underline => el()
                    .absolute(left, top + cell_h - CARET)
                    .size(cell_w, CARET),
                _ => return None,
            };
            Some(
                at.key("terminal-cursor")
                    .fill(screen.cursor_color)
                    .a11y_hidden(),
            )
        });
        el().child(drawn).children(line).children(caret)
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
                let at = cell_at(ev.x - PAD, ev.y - PAD, (cell_w, cell_h));
                let sent = tab.screen.wheel(ev.dy, cell_h, at);
                tab.link.write(sent);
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
        tab.size = Some((cols, lines));
    }
}

/// The cell under a point of the grid, clamped to it by the screen.
fn cell_at(x: f32, y: f32, (w, h): (f32, f32)) -> (u16, u16) {
    (
        (x / w).floor().max(0.0) as u16,
        (y / h).floor().max(0.0) as u16,
    )
}

/// Whether `ev` is the chord `c` the terminal keeps for itself: Ctrl+Shift, and ⌘ on macOS, where Ctrl alone is the
/// shell's. By the physical key when there is one, so another layout's letter is the same chord.
fn chord(ev: &KeyEvent, physical: Option<PhysicalKeyCode>, c: char) -> bool {
    let m = ev.mods;
    let on = keys::letter(physical).map_or(ev.key == Key::Command(c), |letter| letter == c);
    on && ((m.ctrl && m.shift && !m.alt)
        || (cfg!(target_os = "macos") && m.cmd && !m.ctrl && !m.shift))
}

fn key<S: Host>(s: &mut S, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let physical = tx.physical_key();
    if chord(ev, physical, 'v') {
        tx.read_clipboard(|s: &mut S, content, _| {
            let theme = *s.theme();
            let held = s.store_mut().get_mut::<Panel>();
            held.claim();
            if let Some(tab) = held.screen() {
                let bytes = tab.screen.paste(content.text());
                tab.link.write(bytes);
                tab.screen.draw(&theme, style());
            }
        });
        return true;
    }
    if chord(ev, physical, 'c') {
        let held = s.store_mut().get_mut::<Panel>();
        match held.screen().and_then(|tab| tab.screen.selected()) {
            Some(text) => tx.copy(text),
            // ⌘C with nothing selected is the app's; Ctrl+Shift+C is no interrupt either way.
            None => return !(cfg!(target_os = "macos") && ev.mods.cmd),
        }
        return true;
    }
    if chord(ev, physical, 'f') {
        let held = s.store_mut().get_mut::<Panel>();
        held.finding = true;
        tx.focus(FIND, false);
        return true;
    }
    send(s, ev, tx)
}

/// A key to the shell, with Ctrl when the key row's Ctrl is latched; the latch lasts one key.
fn send<S: Host>(s: &mut S, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let theme = *s.theme();
    let held = s.store_mut().get_mut::<Panel>();
    held.claim();
    let mut ev = ev.clone();
    if held.ctrl && matches!(&ev.key, Key::Text(text) if text.chars().count() == 1) {
        held.ctrl = false;
        ev.mods.ctrl = true;
    }
    // Ctrl+м is no control character: the shell gets the physical key's, as Ghostty sends it.
    if ev.mods.ctrl
        && let Some(letter) = keys::letter(tx.physical_key())
        && match &ev.key {
            Key::Text(text) => !text.is_ascii(),
            Key::Command(ch) => !ch.is_ascii(),
            _ => false,
        }
    {
        ev.key = Key::Text(letter.to_string());
    }
    let Some(press) = keys::press(&ev) else {
        return false;
    };
    let Some(tab) = held.screen() else {
        return false;
    };
    let bytes = tab.screen.key(&press);
    tab.link.write(bytes);
    tab.screen.draw(&theme, style());
    tx.instant();
    true
}

/// The pointer on the grid: a finger scrolls; a program that reads the mouse gets it (Shift selects anyway);
/// otherwise a press selects (two for a word, three for a line, Option or Alt for a block) and ⌘-click (Ctrl-click
/// elsewhere) opens the link under it.
fn drag<S: Host>(s: &mut S, d: &mut Drag, tx: &mut Tx) {
    let theme = *s.theme();
    let (mods, button) = (tx.mods(), tx.button());
    let held = s.store_mut().get_mut::<Panel>();
    if d.phase == Phase::Down {
        held.claim();
    }
    let size = held.cell.unwrap_or_else(cell);
    let Some(tab) = held.screen() else {
        return;
    };
    let at = cell_at(d.x, d.y, size);
    let moved = d.dx.hypot(d.dy) > 3.0;
    let follow = if cfg!(target_os = "macos") {
        mods.cmd
    } else {
        mods.ctrl
    };
    if d.touch {
        if d.phase == Phase::Move {
            let sent = tab.screen.wheel(d.dy - d.data, size.1, at);
            d.data = d.dy;
            tab.link.write(sent);
        }
    } else if tab.screen.tracking() && !mods.shift {
        let button = match button {
            PointerButton::Middle => mouse::Button::Middle,
            PointerButton::Secondary => mouse::Button::Right,
            _ => mouse::Button::Left,
        };
        let action = match d.phase {
            Phase::Down => mouse::Action::Press,
            Phase::Move => mouse::Action::Motion,
            Phase::Up => mouse::Action::Release,
        };
        let mut held_mods = GMods::empty();
        held_mods.set(GMods::CTRL, mods.ctrl);
        held_mods.set(GMods::ALT, mods.alt);
        let sent = tab.screen.report(action, Some(button), at, held_mods);
        tab.link.write(sent);
    } else if button == PointerButton::Primary {
        match d.phase {
            Phase::Down if follow => {}
            Phase::Down => tab.screen.press(at, d.clicks),
            Phase::Move if !follow && moved => tab.screen.extend(at, mods.alt),
            Phase::Up if follow && !moved => {
                if let Some(url) = tab.screen.link(at) {
                    let _ = tx.open_url(&url);
                }
            }
            // A selection is a copy, as on web: a single click dropped it, so only a drag or a word/line copies.
            Phase::Up if !follow => {
                if let Some(text) = tab.screen.selected() {
                    tx.copy(text);
                }
            }
            _ => {}
        }
    }
    tab.screen.draw(&theme, style());
    tx.instant();
}

/// The find bar under the tabs: what is looked for, which hit of how many, older and newer, and close.
fn find_bar<S: Host>(t: &Theme, held: &Panel, screen: Option<&Screen>) -> El {
    let count = match screen.and_then(|screen| screen.found) {
        Some((index, total)) => format!("{} of {total}", index + 1),
        None if held.query.text.is_empty() => String::new(),
        None => "No results".to_owned(),
    };
    let field = text_input(&held.query, type_::META)
        .key(FIND)
        .label("Find in terminal")
        .placeholder("Find", t.faint)
        .color(t.ink)
        .single_line()
        .grow(1.0)
        .px(8.0)
        .py(4.0)
        .fill(t.sunken)
        .border(1.0, t.edge_soft)
        .on_edit(|s: &mut S| &mut s.store_mut().get_mut::<Panel>().query)
        .on_input_change(|s: &mut S, _: &mut Tx| {
            let theme = *s.theme();
            let held = s.store_mut().get_mut::<Panel>();
            let needle = held.query.text.clone();
            if let Some(tab) = held.screen() {
                if tab.screen.find(&needle) > 0 {
                    tab.screen.step(true);
                }
                tab.screen.draw(&theme, style());
            }
        })
        // Enter goes on to older output, as a search up from the prompt does.
        .on_submit(|s: &mut S, _: &mut Tx| step(s, true));
    row()
        .key("terminal-find-bar")
        .role("search")
        .w_full()
        .gap(6.0)
        .px(8.0)
        .py(4.0)
        .center_y()
        .fill(t.panel)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.edge_soft)
        .on_escape(|s: &mut S, tx: &mut Tx| unfind(s, tx))
        .child(field)
        .child(text(count).font(type_::META).color(t.muted))
        .child(
            icon_button::view(
                t,
                "terminal-find-older",
                "Older",
                &CHEVRON_UP,
                icon_button::ICON_SM,
                None,
            )
            .on_press(|s: &mut S| step(s, true)),
        )
        .child(
            icon_button::view(
                t,
                "terminal-find-newer",
                "Newer",
                &CHEVRON_DOWN,
                icon_button::ICON_SM,
                None,
            )
            .on_press(|s: &mut S| step(s, false)),
        )
        .child(
            icon_button::view(
                t,
                "terminal-find-close",
                "Close find",
                &X,
                icon_button::ICON_SM,
                None,
            )
            .on_press(|s: &mut S, tx: &mut Tx| unfind(s, tx)),
        )
}

fn step<S: Host>(s: &mut S, older: bool) {
    let theme = *s.theme();
    if let Some(tab) = s.store_mut().get_mut::<Panel>().screen() {
        tab.screen.step(older);
        tab.screen.draw(&theme, style());
    }
}

fn unfind<S: Host>(s: &mut S, tx: &mut Tx) {
    let theme = *s.theme();
    let held = s.store_mut().get_mut::<Panel>();
    held.finding = false;
    held.query = TextEdit::default();
    if let Some(tab) = held.screen() {
        tab.screen.unfind();
        tab.screen.draw(&theme, style());
    }
    tx.focus(SCREEN, false);
}

/// What a phone's keyboard lacks, above it: Esc, Tab, a Ctrl that holds for the next key, the arrows and a few
/// characters a shell wants. Nothing here takes the keyboard from the screen.
fn key_row<S: Host>(t: &Theme, ctrl: bool) -> El {
    // Each key: its id, what a reader hears, what it sends, and what it shows.
    let named: [(&str, &str, Key, &str); 5] = [
        ("tab", "Tab", Key::Tab, "tab"),
        ("left", "Left", Key::Left, "←"),
        ("down", "Down", Key::Down, "↓"),
        ("up", "Up", Key::Up, "↑"),
        ("right", "Right", Key::Right, "→"),
    ];
    let cap = |id: &str, words: &str, lit: bool| {
        text(words.to_owned())
            .key(format!("terminal-key/{id}"))
            .role("button")
            .font(type_::META)
            .color(if lit { t.on_accent } else { t.ink })
            .fill(if lit { t.accent } else { t.raised })
            .radius(6.0)
            .px(10.0)
            .py(8.0)
    };
    let mut keys =
        vec![
            cap("esc", "esc", false)
                .label("Escape")
                .on_press(|s: &mut S, tx: &mut Tx| {
                    tap(s, tx, Key::Escape);
                }),
        ];
    keys.push(
        cap("ctrl", "ctrl", ctrl)
            .label("Control")
            .on_press(|s: &mut S, tx: &mut Tx| {
                let held = s.store_mut().get_mut::<Panel>();
                held.ctrl = !held.ctrl;
                // A press outside the screen takes the keyboard from it: give it back, so a phone's stays up.
                tx.focus(SCREEN, false);
            }),
    );
    for (id, name, key, shown) in named {
        keys.push(
            cap(id, shown, false)
                .label(name)
                .on_press(move |s: &mut S, tx: &mut Tx| {
                    tap(s, tx, key.clone());
                }),
        );
    }
    for typed in ["|", "~", "/", "-"] {
        keys.push(
            cap(typed, typed, false).on_press(move |s: &mut S, tx: &mut Tx| {
                tap(s, tx, Key::Text(typed.to_owned()));
            }),
        );
    }
    row()
        .key("terminal-keys")
        .w_full()
        .gap(6.0)
        .px(8.0)
        .py(6.0)
        .fill(t.panel)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.edge_soft)
        .children(keys)
}

fn tap<S: Host>(s: &mut S, tx: &mut Tx, key: Key) {
    send(
        s,
        &KeyEvent {
            key,
            mods: Mods::default(),
        },
        tx,
    );
    tx.focus(SCREEN, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(key: Key, mods: Mods) -> KeyEvent {
        KeyEvent { key, mods }
    }

    #[test]
    fn a_paste_chord_is_read_by_the_physical_key() {
        let ctrl_shift = Mods {
            ctrl: true,
            shift: true,
            cmd: !cfg!(target_os = "macos"),
            ..Mods::default()
        };
        let ctrl = Mods {
            ctrl: true,
            cmd: !cfg!(target_os = "macos"),
            ..Mods::default()
        };
        let v = Some(PhysicalKeyCode::KeyV);
        // Ctrl+Shift+V pastes whatever the layout typed; Ctrl+V alone is the shell's.
        assert!(chord(&ev(Key::Text("М".into()), ctrl_shift), v, 'v'));
        assert!(!chord(&ev(Key::Text("\u{16}".into()), ctrl), v, 'v'));
        assert!(!chord(&ev(Key::Text("V".into()), ctrl_shift), v, 'c'));
        // No physical key (a script, a phone's keyboard): the character decides.
        assert!(chord(&ev(Key::Command('v'), ctrl_shift), None, 'v'));
        if cfg!(target_os = "macos") {
            let cmd = Mods {
                cmd: true,
                logo: true,
                ..Mods::default()
            };
            assert!(chord(&ev(Key::Command('м'), cmd), v, 'v'));
        }
    }

    #[test]
    fn a_physical_key_names_its_us_letter() {
        assert_eq!(keys::letter(Some(PhysicalKeyCode::KeyV)), Some('v'));
        assert_eq!(keys::letter(Some(PhysicalKeyCode::Digit1)), None);
        assert_eq!(keys::letter(None), None);
    }
}
