//! Rune's key events as Ghostty's: the key, its modifiers, its text and its unshifted character, which
//! Ghostty's encoder turns into what the shell reads (legacy xterm, modifyOtherKeys or the Kitty protocol).
//! Ported from opencode-rune's `features/terminal-surface/src/input.rs` (MIT, `LICENSE.opencode-rune`).

use libghostty_vt::key::{Key as G, Mods as GMods};
use pi_durable_agent_native_sdk::rune::{Key, KeyEvent, PhysicalKeyCode, dom_code};

/// One key as Ghostty's encoder takes it.
pub struct Press {
    pub key: G,
    pub mods: GMods,
    /// Shift when it made the text (`!`, `:`), so the Kitty protocol sends the text, not a CSI u chord.
    pub consumed: GMods,
    pub text: Option<String>,
    pub unshifted: Option<char>,
}

/// The letter on a physical key, as the US layout names it: what a chord means whatever the layout typed.
pub fn letter(code: Option<PhysicalKeyCode>) -> Option<char> {
    let name = dom_code(code?)?.strip_prefix("Key")?;
    name.chars().next().map(|ch| ch.to_ascii_lowercase())
}

/// `None` for a key the shell does not get: ⌘ chords stay the app's, as do keys with no terminal meaning.
pub fn press(ev: &KeyEvent) -> Option<Press> {
    let m = ev.mods;
    if cfg!(target_os = "macos") && m.cmd {
        return None;
    }
    // Off macOS a Ctrl chord arrives with `cmd` set, as Rune's primary modifier.
    let ctrl = m.ctrl || (!cfg!(target_os = "macos") && m.cmd);
    let (key, text, unshifted) = match &ev.key {
        Key::Enter => (G::Enter, None, Some('\r')),
        Key::Backspace => (G::Backspace, None, Some('\u{7f}')),
        Key::Delete => (G::Delete, None, None),
        Key::Tab => (G::Tab, None, Some('\t')),
        Key::Escape => (G::Escape, None, Some('\u{1b}')),
        Key::Up => (G::ArrowUp, None, None),
        Key::Down => (G::ArrowDown, None, None),
        Key::Left => (G::ArrowLeft, None, None),
        Key::Right => (G::ArrowRight, None, None),
        Key::Home => (G::Home, None, None),
        Key::End => (G::End, None, None),
        Key::PageUp => (G::PageUp, None, None),
        Key::PageDown => (G::PageDown, None, None),
        Key::Insert => (G::Insert, None, None),
        Key::Function(n @ 1..=12) => (F_KEYS[usize::from(*n - 1)], None, None),
        Key::Command(c) => {
            let (key, base) = us_key(*c);
            (key, None, Some(base))
        }
        Key::Text(s) => {
            let mut chars = s.chars();
            let first = chars.next()?;
            if chars.next().is_none() {
                // A Ctrl chord may arrive as its control character: Ghostty wants the key it is on.
                let folded = match first {
                    '\u{1}'..='\u{1a}' if ctrl => char::from(first as u8 + 0x60),
                    '\0' if ctrl => ' ',
                    _ => first,
                };
                let (key, base) = us_key(folded);
                let text = (!ctrl && !m.alt).then(|| s.clone());
                (key, text, Some(base))
            } else {
                (G::Unidentified, Some(s.clone()), Some(first))
            }
        }
        _ => return None,
    };
    let mut mods = GMods::empty();
    mods.set(GMods::SHIFT, m.shift);
    mods.set(GMods::CTRL, ctrl);
    mods.set(GMods::ALT, m.alt);
    let mut consumed = GMods::empty();
    consumed.set(
        GMods::SHIFT,
        m.shift
            && text
                .as_deref()
                .is_some_and(|t| !t.chars().any(char::is_control)),
    );
    Some(Press {
        key,
        mods,
        consumed,
        text,
        unshifted,
    })
}

const F_KEYS: [G; 12] = [
    G::F1,
    G::F2,
    G::F3,
    G::F4,
    G::F5,
    G::F6,
    G::F7,
    G::F8,
    G::F9,
    G::F10,
    G::F11,
    G::F12,
];
const LETTERS: [G; 26] = [
    G::A,
    G::B,
    G::C,
    G::D,
    G::E,
    G::F,
    G::G,
    G::H,
    G::I,
    G::J,
    G::K,
    G::L,
    G::M,
    G::N,
    G::O,
    G::P,
    G::Q,
    G::R,
    G::S,
    G::T,
    G::U,
    G::V,
    G::W,
    G::X,
    G::Y,
    G::Z,
];
const DIGITS: [G; 10] = [
    G::Digit0,
    G::Digit1,
    G::Digit2,
    G::Digit3,
    G::Digit4,
    G::Digit5,
    G::Digit6,
    G::Digit7,
    G::Digit8,
    G::Digit9,
];
/// The US layout's shifted digit row, indexed by the digit it shares a key with.
const SHIFTED_DIGITS: &str = ")!@#$%^&*(";

/// The US-layout key `ch` is on, and that key's unshifted character; a character on no US key is unidentified.
fn us_key(ch: char) -> (G, char) {
    let lower = ch.to_ascii_lowercase();
    if lower.is_ascii_lowercase() {
        return (LETTERS[usize::from(lower as u8 - b'a')], lower);
    }
    if let Some(digit) = ch
        .to_digit(10)
        .or_else(|| SHIFTED_DIGITS.find(ch).and_then(|i| u32::try_from(i).ok()))
    {
        return (DIGITS[digit as usize], char::from(b'0' + digit as u8));
    }
    match ch {
        ' ' => (G::Space, ' '),
        '-' | '_' => (G::Minus, '-'),
        '=' | '+' => (G::Equal, '='),
        '[' | '{' => (G::BracketLeft, '['),
        ']' | '}' => (G::BracketRight, ']'),
        '\\' | '|' => (G::Backslash, '\\'),
        ';' | ':' => (G::Semicolon, ';'),
        '\'' | '"' => (G::Quote, '\''),
        ',' | '<' => (G::Comma, ','),
        '.' | '>' => (G::Period, '.'),
        '/' | '?' => (G::Slash, '/'),
        '`' | '~' => (G::Backquote, '`'),
        _ => (G::Unidentified, ch),
    }
}
