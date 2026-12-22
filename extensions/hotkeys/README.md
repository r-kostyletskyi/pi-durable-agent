# Hotkeys

Keyboard shortcuts bound to physical keys (`KeyboardEvent.code`), so they work across keyboard
layouts. It runs the shell's commands through `@/sdk/commands.ts` and supplies each command's first
binding to the core's [keyboard hints](../../docs/extensions.md#keys-for-a-shell-command). Disabling
the extension removes both its shortcuts and its hints.

## Usage

Press the prefix, release it, then press the second key within 1.5 seconds. The status bar shows the
armed prefix. A second prefix passes that key through to the browser; an unbound second key cancels
the sequence and is consumed.

Commands and their default bindings (`ctrl+a` is the prefix):

| Command                      | Default                   | Does                                         |
| ---------------------------- | ------------------------- | -------------------------------------------- |
| `session.new`                | none                      | New session in the folder on screen          |
| `session.new.pick`           | `prefix+c`                | New session, folder picker first             |
| `session.search`             | `prefix+f`                | Session search                               |
| `session.rename`             | `prefix+r`, `prefix+,`    | Renames the session                          |
| `session.prev`               | `shift+left`, `prefix+p`  | Previous session                             |
| `session.next`               | `shift+right`, `prefix+n` | Next session                                 |
| `sidebar.toggle`             | `prefix+b`                | Collapses or expands the sidebar to its rail |
| `sidebar.focus`              | `prefix+s`                | Puts the keyboard on the open session's row  |
| `extension.git-history.open` | `prefix+g`                | [Git history](../git-history/README.md) list |
| `extension.terminal.open`    | `prefix+t`                | [Terminal](../terminal/README.md) page       |

`sidebar.toggle` is the same toggle as the button in the sidebar header and saves the same state. The
rail exists from `lg` up; below that the sidebar is a full-screen sheet, where the key flips the
saved state and nothing on screen moves.

`sidebar.focus` outlines the open session's row (the first row when it has none on screen). Up and
Down open the previous or next session while the row keeps the keyboard; the composer does not take
it. Enter gives the caret to the composer. Moving focus out of the list ends it. Below `lg` the
closed sheet has no rows to outline.

An extension's own command is named `extension.<folder>.<command>`. The core knows no extension by
name; this file is the only place a key is given to one. It is bound here rather than by the
extension, and newer versions add their defaults to an older file.

## Configuration

`hotkeys.json` in the server's data directory (normally `data/hotkeys.json`), shaped like the
defaults above: `{ "prefix": "ctrl+a", "keys": { "<command>": ["<binding>", …] } }`.

- Override only the entries you need. A command accepts one binding string or a list; `[]` unbinds
  it. Missing or invalid entries keep their defaults; a missing or broken file uses all defaults.
- Modifiers are `ctrl`, `alt`, `shift` and `meta`. Keys are letters, digits, arrows (`left`, `right`,
  `up`, `down`), `escape`, `enter`, `tab`, `space`, and `, . - / [ ]`. A prefix needs Ctrl, Alt or
  Meta. A non-prefixed printable key also needs one of those modifiers.
- Each mounted browser reads the map once. After editing the file, reload that page.

## Behavior

- A normal field keeps its keys except the prefix.
- A field inside `[data-shell-keys]`, including the composer's textarea, also lets unprefixed shell
  shortcuts through, so Shift+Left/Right switches sessions there.
- A field inside `[data-own-keys]`, such as the terminal, keeps every key but the prefix and the key after it: the
  prefix arms there, and pressed twice it reaches the shell, so Ctrl+A twice is the shell's Ctrl+A.
- Dialogs keep the keyboard unless a prefix sequence was already armed.
- Composition input and repeated key presses do not run commands.

## Native client

`native/` reads the same `keymap` and runs it over every key before the focused element sees it (the SDK's `key`
hook, Rune's `App::on_key_capture`), by the physical key as web binds `KeyboardEvent.code`: the prefix arms for 1.5
seconds and shows in the status bar's end, the prefix twice passes the key on, the key after it runs its command
or is eaten. A key without the prefix is a shortcut only while no text field has the keyboard. An element whose key
starts with the SDK's `OWN_KEYS` (the terminal's screen) keeps every key but the prefix and the key after it: the
prefix twice sends it to the shell, so there Ctrl+A twice is the shell's Ctrl+A. Off macOS, `meta` in the prefix
means Ctrl, so a `meta+a` prefix arms on ⌘A on a Mac and on Ctrl+A on Windows.

On macOS, outside the terminal's screen, a PC-style Ctrl chord is sent again as the chord it stands for, as
Karabiner's PC-Style rules map them: Ctrl+A, C, V, X, Z as ⌘, Ctrl+Y as ⇧⌘Z, Ctrl+Left, Right, Backspace and Delete as
Option, Ctrl+Up and Down as ⌘. It is meant for a Karabiner that leaves this app out, so the terminal gets its Ctrl.
The letter is the physical key, whatever the layout. The ⌘ chord comes back through the keymap, so with a `meta+a`
prefix Ctrl+A arms it too, and Ctrl+A twice selects all.

A command runs only when a half of the native client has it (`Half::commands`): today `extension.terminal.open`,
or when the native shell has it: today `sidebar.focus`. The core's other commands (`session.new`, `session.prev`,
`sidebar.toggle`, …) are not commands there yet, so their keys do nothing natively; a prefixed one is still eaten.
Natively, Up, Down and Return walk any session row that has the keyboard, a Tab included, not only after
`sidebar.focus`. The file is read once, at start.
