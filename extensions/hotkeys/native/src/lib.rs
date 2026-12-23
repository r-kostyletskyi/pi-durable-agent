//! The native half of `web.tsx`: the server's keymap (`keymap`) on the app's keys, a prefix and then a key, each
//! running a half's command by name. The rules are `refs.ts`'s `step`: the prefix arms for 1.5 seconds, the prefix
//! again passes the key on, an unbound key cancels and is eaten; an element whose key starts with `OWN_KEYS` (a
//! terminal) keeps every key but the prefix and the key after it. A command no half of this app has leaves its key
//! alone.

use std::collections::BTreeMap;

use pi_durable_agent_native_sdk::rune::{
    El, Key, KeyEvent, Latest, Mods, PhysicalKeyCode, Tx, WakeKey, physical_key_from_dom, text,
};
use pi_durable_agent_native_sdk::serde_json::{self, Value};
use pi_durable_agent_native_sdk::theme::text as type_;
use pi_durable_agent_native_sdk::{Half, Host, OWN_KEYS, StatusItem};
use serde::Deserialize;

/// Web's `ARMED_MS`, in seconds.
const ARMED: f64 = 1.5;
const DISARM: WakeKey = WakeKey::new(0x686f_746b_6579);

#[derive(Debug, Deserialize)]
struct Keymap {
    prefix: String,
    keys: BTreeMap<String, Vec<String>>,
}

/// `refs.ts`'s `Binding`, with the key as Rune names it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Binding {
    prefixed: bool,
    ctrl: bool,
    alt: bool,
    shift: bool,
    meta: bool,
    code: PhysicalKeyCode,
}

/// `refs.ts`'s `codeOf`: the `KeyboardEvent.code` a key of a binding names.
fn code_of(key: &str) -> Option<PhysicalKeyCode> {
    let code = match key {
        "left" => "ArrowLeft".to_owned(),
        "right" => "ArrowRight".to_owned(),
        "up" => "ArrowUp".to_owned(),
        "down" => "ArrowDown".to_owned(),
        "escape" => "Escape".to_owned(),
        "enter" => "Enter".to_owned(),
        "tab" => "Tab".to_owned(),
        "space" => "Space".to_owned(),
        "," => "Comma".to_owned(),
        "." => "Period".to_owned(),
        "-" => "Minus".to_owned(),
        "/" => "Slash".to_owned(),
        "[" => "BracketLeft".to_owned(),
        "]" => "BracketRight".to_owned(),
        letter if letter.len() == 1 && letter.chars().all(|ch| ch.is_ascii_lowercase()) => {
            format!("Key{}", letter.to_ascii_uppercase())
        }
        digit if digit.len() == 1 && digit.chars().all(|ch| ch.is_ascii_digit()) => {
            format!("Digit{digit}")
        }
        _ => return None,
    };
    physical_key_from_dom(&code)
}

/// `refs.ts`'s `parseBinding`; the server's keymap is already checked, so a binding that does not parse is skipped.
fn parse(text: &str) -> Option<Binding> {
    let lower = text.to_lowercase();
    let mut parts: Vec<&str> = lower.split('+').map(str::trim).collect();
    let code = code_of(parts.pop()?)?;
    let mut binding = Binding {
        prefixed: false,
        ctrl: false,
        alt: false,
        shift: false,
        meta: false,
        code,
    };
    for part in parts {
        match part {
            "prefix" => binding.prefixed = true,
            "ctrl" => binding.ctrl = true,
            "alt" => binding.alt = true,
            "shift" => binding.shift = true,
            "meta" => binding.meta = true,
            _ => return None,
        }
    }
    Some(binding)
}

fn matches(binding: &Binding, code: PhysicalKeyCode, mods: Mods) -> bool {
    binding.code == code
        && binding.ctrl == mods.ctrl
        && binding.alt == mods.alt
        && binding.shift == mods.shift
        && binding.meta == mods.logo
}

#[derive(Default)]
struct Hotkeys {
    asked: bool,
    read: Latest<Result<Value, String>>,
    prefix_text: String,
    prefix: Option<Binding>,
    bindings: Vec<(String, Binding)>,
    /// When the prefix was pressed (`Tx::clock`), while it waits for the next key.
    armed: Option<f64>,
    /// The key that ran a command, until another key goes down: its repeats are the shortcut's too.
    ran: Option<PhysicalKeyCode>,
}

pub fn half<S: Host>() -> Half<S> {
    Half {
        status: vec![StatusItem {
            id: "hotkeys",
            slot: "end",
            order: 0,
            view: armed::<S>,
        }],
        poll: Some(poll::<S>),
        key: Some(key::<S>),
        ..Half::default()
    }
}

fn poll<S: Host>(s: &mut S, tx: &mut Tx) -> bool {
    let (actions, waker) = (s.actions(), s.waker());
    let held = s.store_mut().get_mut::<Hotkeys>();
    if let Some(waker) = waker {
        held.read.set_waker(waker);
    }
    if !held.asked {
        held.asked = true;
        held.read.request((), move |()| {
            actions.call("hotkeys", "keymap", None, &Value::Null)
        });
    }
    let mut changed = false;
    // A keymap that cannot be read binds nothing here: the defaults are the server's to merge.
    if let Some(Ok(answer)) = held.read.take()
        && let Ok(keymap) = serde_json::from_value::<Keymap>(answer)
    {
        held.prefix = parse(&keymap.prefix)
            .filter(|binding| !binding.prefixed)
            .map(primary);
        held.prefix_text = keymap.prefix;
        held.bindings = keymap
            .keys
            .into_iter()
            .flat_map(|(command, texts)| {
                texts
                    .iter()
                    .filter_map(|text| parse(text))
                    .map(|binding| (command.clone(), binding))
                    .collect::<Vec<_>>()
            })
            .collect();
        changed = true;
    }
    if let Some(at) = held.armed {
        if tx.clock() >= at + ARMED {
            held.armed = None;
            changed = true;
        } else {
            tx.wake_at_key(DISARM, at + ARMED);
        }
    }
    changed
}

/// Off macOS, `meta` in the prefix is Ctrl, the platform's primary modifier: one keymap arms on ⌘A and on Ctrl+A.
fn primary(mut binding: Binding) -> Binding {
    if !cfg!(target_os = "macos") && binding.meta {
        binding.meta = false;
        binding.ctrl = true;
    }
    binding
}

/// Whether the key is the prefix, or on macOS the PC-style Ctrl chord standing for it: the terminal's screen gets
/// no `pc_style` resend, so the same physical keys arm it there.
fn is_prefix(prefix: Option<Binding>, ev: &KeyEvent, code: PhysicalKeyCode) -> bool {
    prefix.is_some_and(|prefix| {
        matches(&prefix, code, ev.mods)
            || pc_style(ev, code).is_some_and(|sent| matches(&prefix, code, sent.mods))
    })
}

fn key<S: Host>(s: &mut S, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let own = tx.focused().is_some_and(|key| key.starts_with(OWN_KEYS));
    // A key a script or an input method made may carry no physical key: the character's own key stands in.
    let Some(code) = tx.physical_key().or_else(|| match &ev.key {
        // A Ctrl chord may arrive as its control character.
        Key::Text(text) => match text.chars().next() {
            Some(ch @ '\u{1}'..='\u{1a}') => code_of(&char::from(ch as u8 + 0x60).to_string()),
            _ => code_of(&text.to_lowercase()),
        },
        Key::Command(ch) => code_of(&ch.to_string()),
        _ => None,
    }) else {
        return false;
    };
    if !own && let Some(sent) = pc_style(ev, code) {
        // It comes back through here as ⌘, so ⌘A's prefix arms for Ctrl+A too.
        tx.send_key(sent);
        return true;
    }
    let (clock, repeat, typing) = (tx.clock(), tx.key_repeat(), tx.text_focused());
    let held = s.store_mut().get_mut::<Hotkeys>();
    // On iOS a command that moves the keyboard to another field loses the key's release, and Rune repeats it there.
    if repeat && held.ran == Some(code) {
        return true;
    }
    if !repeat {
        held.ran = None;
    }
    let mods = ev.mods;
    let armed = held.armed.is_some_and(|at| clock < at + ARMED);
    if armed {
        held.armed = None;
        if repeat {
            held.armed = Some(clock);
            return true;
        }
        // The prefix twice passes the key on, as tmux does.
        if is_prefix(held.prefix, ev, code) {
            return false;
        }
        let command = held
            .bindings
            .iter()
            .find(|(_, binding)| binding.prefixed && matches(binding, code, mods))
            .map(|(command, _)| command.clone());
        if let Some(command) = command
            && s.run_command(tx, &command)
        {
            s.store_mut().get_mut::<Hotkeys>().ran = Some(code);
        }
        tx.instant();
        // Bound or not, the key after the prefix is the shortcut's.
        return true;
    }
    if is_prefix(held.prefix, ev, code) {
        held.armed = Some(clock);
        tx.wake_at_key(DISARM, clock + ARMED);
        tx.instant();
        return true;
    }
    // A field owns the keys typed into it: a key without the prefix is a shortcut only outside one.
    if own || typing || repeat {
        return false;
    }
    let command = held
        .bindings
        .iter()
        .find(|(_, binding)| !binding.prefixed && matches(binding, code, mods))
        .map(|(command, _)| command.clone());
    let ran = command.is_some_and(|command| s.run_command(tx, &command));
    if ran {
        s.store_mut().get_mut::<Hotkeys>().ran = Some(code);
    }
    ran
}

/// On macOS, a PC-style Ctrl chord as the ⌘ or Option chord it stands for, as Karabiner's PC-Style rules map them:
/// select all, copy, paste, cut, undo, redo, and the word and line moves. Karabiner leaves this app out so the
/// terminal gets its Ctrl; there it is only read to match the prefix.
fn pc_style(ev: &KeyEvent, code: PhysicalKeyCode) -> Option<KeyEvent> {
    let m = ev.mods;
    if !cfg!(target_os = "macos") || !m.ctrl || m.cmd || m.alt || m.logo {
        return None;
    }
    let cmd = Mods {
        cmd: true,
        logo: true,
        shift: m.shift,
        ..Mods::default()
    };
    let (key, mods) = match &ev.key {
        Key::Left | Key::Right | Key::Backspace | Key::Delete => (
            ev.key.clone(),
            Mods {
                alt: true,
                shift: m.shift,
                ..Mods::default()
            },
        ),
        Key::Up | Key::Down => (ev.key.clone(), cmd),
        _ if Some(code) == code_of("y") => (Key::Command('z'), Mods { shift: true, ..cmd }),
        _ => {
            let letter = ['a', 'c', 'v', 'x', 'z']
                .into_iter()
                .find(|letter| Some(code) == code_of(&letter.to_string()))?;
            (Key::Command(letter), cmd)
        }
    };
    Some(KeyEvent { key, mods })
}

/// The armed prefix in the status bar, as web's readout.
fn armed<S: Host>(s: &S, _: &mut Vec<El>) -> Option<El> {
    let held = s.store().get::<Hotkeys>()?;
    held.armed?;
    let t = s.theme();
    Some(
        text(held.prefix_text.clone())
            .font(type_::CODE)
            .color(t.accent)
            .help("Prefix key pressed: waiting for the next key"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_binding_names_a_physical_key_and_its_modifiers() {
        let prefix = parse("ctrl+a").expect("a prefix");
        assert_eq!(prefix.code, PhysicalKeyCode::KeyA);
        assert!(prefix.ctrl && !prefix.prefixed);
        let open = parse("prefix+t").expect("a prefixed key");
        assert!(open.prefixed && open.code == PhysicalKeyCode::KeyT);
        assert_eq!(
            parse("prefix+,").map(|binding| binding.code),
            Some(PhysicalKeyCode::Comma)
        );
        assert_eq!(parse("hyper+x"), None);
        let ctrl = Mods {
            ctrl: true,
            ..Mods::default()
        };
        assert!(matches(&prefix, PhysicalKeyCode::KeyA, ctrl));
        assert!(!matches(&prefix, PhysicalKeyCode::KeyA, Mods::default()));
    }

    #[test]
    fn a_meta_prefix_arms_on_ctrl_on_every_platform() {
        let prefix = parse("meta+a").map(primary);
        let ctrl = KeyEvent {
            key: Key::Text("\u{1}".into()),
            // Rune's primary modifier: off macOS it comes with Ctrl.
            mods: Mods {
                ctrl: true,
                cmd: !cfg!(target_os = "macos"),
                ..Mods::default()
            },
        };
        assert!(is_prefix(prefix, &ctrl, PhysicalKeyCode::KeyA));
        assert!(!is_prefix(prefix, &ctrl, PhysicalKeyCode::KeyB));
        let plain = KeyEvent {
            key: Key::Text("a".into()),
            mods: Mods::default(),
        };
        assert!(!is_prefix(prefix, &plain, PhysicalKeyCode::KeyA));
        if cfg!(target_os = "macos") {
            let cmd = KeyEvent {
                key: Key::Command('a'),
                mods: Mods {
                    cmd: true,
                    logo: true,
                    ..Mods::default()
                },
            };
            assert!(is_prefix(prefix, &cmd, PhysicalKeyCode::KeyA));
        }
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn a_pc_style_ctrl_chord_is_sent_as_its_command_chord() {
        let ctrl = |key: Key| KeyEvent {
            key,
            mods: Mods {
                ctrl: true,
                ..Mods::default()
            },
        };
        let sent = |key: Key, code| pc_style(&ctrl(key), code).map(|ev| (ev.key.clone(), ev.mods));
        let cmd = Mods {
            cmd: true,
            logo: true,
            ..Mods::default()
        };
        // By the physical key, whatever the layout typed.
        assert_eq!(
            sent(Key::Text("с".into()), PhysicalKeyCode::KeyC),
            Some((Key::Command('c'), cmd))
        );
        assert_eq!(
            sent(Key::Text("y".into()), PhysicalKeyCode::KeyY),
            Some((Key::Command('z'), Mods { shift: true, ..cmd }))
        );
        assert_eq!(
            sent(Key::Left, PhysicalKeyCode::ArrowLeft),
            Some((
                Key::Left,
                Mods {
                    alt: true,
                    ..Mods::default()
                }
            ))
        );
        // Ctrl chords with no PC meaning stay Ctrl, and ⌘ is left alone.
        assert_eq!(sent(Key::Text("u".into()), PhysicalKeyCode::KeyU), None);
        assert!(
            pc_style(
                &KeyEvent {
                    key: Key::Command('c'),
                    mods: cmd
                },
                PhysicalKeyCode::KeyC
            )
            .is_none()
        );
    }
}
