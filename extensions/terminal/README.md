# Terminal

Real shells in the session's folder, in tabs on the Terminal page: `node-pty` for the PTY,
`@xterm/headless` with `addon-serialize` for its screen on the server, `@xterm/xterm` with `addon-fit`, `addon-search`, `addon-unicode11` and `addon-clipboard` for the page's screen. The agent
never sees them: no tools, prompt sections or hooks.

## Usage

- **Open it** from the terminal button in the conversation header, or with `prefix+t`
  (`extension.terminal.open`, rebindable in `data/hotkeys.json`). The page takes the conversation's
  place, as Git history does; the button sits before Git history's badge and shows how many tabs the folder has in an accent badge on its top right corner. A folder with none gets
  its first tab when the page opens.
- **New terminal** in a folder's `⋯` menu or a session's starts a shell in that folder and opens the
  Terminal page on it, in that session (for a folder: the open one when it works there, else the
  newest).
- **From the sidebar.** A folder with tabs shows a terminal icon on its header with their count.
  Hovering it with a mouse opens the list of its tabs (a tap or Enter opens it too); picking one opens
  the Terminal page on that tab, in the open session when it works in the folder, else the folder's
  newest. A mouse click on the icon opens the Terminal page straight away, on the folder's last tab
  shown, or its oldest when none was shown since the page loaded. While the Terminal page is open, the tab on screen is filled in its folder's list, as the
  open session's row is. The headers read one list of every folder's tabs (`folders`), polled every 3 seconds while
  the page is shown, so a new tab shows there within that time.
- **From the home page.** In the column right of the sessions (under them on a phone), a Terminals group lists every folder that has tabs, by the
  folder's own name, with its tabs under it; a row opens the Terminal page on that tab, in the
  folder's newest session. It reads the same list the sidebar does.
- **Tabs.** `+` starts a new shell in a new tab; a tab's title is what runs in it now (`zsh`, `node`,
  `nvim`), re-read every 2 seconds. Close (the `×` in the toolbar) ends the tab's shell and the tab;
  closing the last tab returns to the conversation. Each tab also has its own `×` beside its title,
  which closes that tab the same way, active or not. The page comes back to the tab the folder showed
  last.

- **Stop, Restart and Close** (the toolbar's and a tab's `×`) ask before ending a program. The panel reads `state` when the button is
  pressed, never a remembered value, and when the foreground process is not the shell itself (`nvim`,
  `sleep`) the dialog names it and asks first; cancelling puts the caret back in the terminal.
- A stopped shell keeps its tab, says so and waits for "Start a new shell"; nothing restarts it by
  itself. The exception is the folder's only tab: when its shell exits or is stopped, the tab is
  removed and the page returns to the conversation, as Close does. One stop, restart or close runs at a time, and the page says stopped only once `close`
  succeeded.
- **Keys.** The shell keeps its keys. The page stops propagation (`attachCustomKeyEventHandler`) so
  the shell's Escape does not reach the app, and its container carries
  `data-own-keys`, which [Hotkeys](../hotkeys/README.md) reads so the shell keeps every key but
  the prefix and the key after it; the prefix twice sends it to the shell. `macOptionClickForcesSelection` keeps Option+drag selecting under nvim's mouse mode, and
  `addon-clipboard` handles OSC 52, so a yank in nvim or tmux reaches the clipboard.
  `macOptionIsMeta` is deliberately not set: it would eat Option-typed characters.
- **Find** is a bar under the tabs, opened by `⌘F` on macOS or Ctrl+Shift+F elsewhere (Ctrl+F stays the
  shell's): `addon-search` over the screen and its scrollback, case-insensitive, with "k of n" or "No
  results". Typing picks the newest hit; Enter or the up arrow goes to older output, the down arrow to
  newer; Escape or `×` closes it and gives the keyboard back to the screen. Hits are outlined in `--role-warn`
  and the picked one is filled in `--role-raised` with an `--role-accent` outline (the addon takes only
  `#RRGGBB`, which the theme's names are; a filled `warn` would hide the text in the dark flavours). The
  picked hit is a selection, which the page does not copy.
- **Look.** The page reads `--role-sunken`, `--role-ink`, `--role-accent`, `--role-raised` and
  Catppuccin's palette names out of `getComputedStyle(document.documentElement)`, and re-reads them
  when `data-flavour` moves. The font mirrors the Ghostty config (`~/.config/ghostty/config.ghostty`):
  `JetBrainsMonoNL Nerd Font`, light, 14.5 px, then the app's `--font-mono` and
  `Symbols Nerd Font Mono` as fallbacks. `document.fonts.load` waits for the font before the cell is
  measured.

## Configuration

The `postinstall` script sets the execute bit on `node-pty`'s `spawn-helper` in the shipped
prebuilds (node-pty 1.1.0's tarball lacks it, and a PTY fails with `posix_spawnp failed`). Where
node-pty builds from source the bit is already set and the step does nothing.

## Behavior

- **Shells belong to the folder**, one per tab: every session whose folder (`cwd`) is the same sees
  the same tabs, so a server started from one session is there in the next. `create` starts one in
  the folder with the person's `$SHELL` (`/bin/zsh` when unset; a login shell on macOS),
  `TERM=xterm-256color`, at 80 by 24 until the page resizes it. The environment drops `TERM_PROGRAM`,
  `TMUX`, `FORCE_COLOR`, `CLAUDECODE`, `PI_*` and `VSCODE_*`, so the shell does not think it runs
  inside the agent or an editor.
- **Output is a buffer and a number.** `seq` counts every character the shell has sent since it
  started; the buffer keeps the last 256 KB. `read` takes
  `after` and long-polls up to 25 seconds for the rest, one answer per burst (output arriving within
  8 ms of the first leaves together). A reader older than the buffer gets what is left and carries on
  from the new `seq`. Each reader keeps its own `after`, so two pages on one tab both see everything.
  Only the active tab is mounted, so a page holds one read, not one per tab (a browser allows six
  connections to one host); a failed read is retried every 2 seconds from the same `after`.
- **Attaching gets the screen, not the output.** Each shell also feeds `@xterm/headless`, and `open`
  answers its screen through `@xterm/addon-serialize`: the last 1000 lines of scrollback, the full-screen
  buffer, colours, the cursor, and the modes a program set long ago (mouse tracking, bracketed paste,
  application cursor keys), with the `seq` it is current to. The addon has no mouse encoding, so the server
  watches `?1006`, `?1015` and `?1016` itself and appends the one in force. The snapshot holds no queries,
  so nothing the page answers lands in the shell as typed text. A page at another size resizes the shell
  first, and a full-screen program redraws for the new size by itself.
- **Actions:** `list` (the folder's tabs: `id`, `title`, `exited`), `create` (a new tab, answering
  its `id`), and, each with `tab`: `open` (attach, or start a new shell in a tab whose shell ended,
  `{ cols, rows }`), `write` (`{ data }`), `read` (`{ after }`, and `wait` in milliseconds, 25 000 at most and by default; `null` when nothing came in that time; an answer also says the shell's `cols` and `rows`), `resize`
  (`{ cols, rows }`), `state` (the shell's name and the foreground program's, from `pty.process`),
  `close` (kill, keep the tab) and `remove` (kill, drop the tab). Sizes are integers from 1 to 32767,
  tabs whole numbers from 1; every other argument is checked at the boundary and refused with a 400.
  A shell that exits reports `exited` in the next answer, and the next `open` starts a new one.
- **The header's count follows the tabs.** A tab created or removed, or a shell that exits by itself,
  calls `host.notifySessionChanged` for every session that used the folder's terminal.
- **Ending a shell ends its process group.** `close`, `remove`, a reload, and the deletion of the last
  session that used the folder's terminal (`host.onSessionGone`) send `SIGHUP` to the shell's group
  and `SIGKILL` two seconds later if it is still there.

## Native client

`native/` draws the header's terminal button with the folder's tab count, and the Terminal page in the conversation's
place: the tabs with their titles and own `×`, `+`, and the screen of the tab shown. It talks to the same actions, so
web and the native client see the same shells. The page belongs to the session it was opened in: opening another
session shows that session's conversation, as web's does. One page shows at a time: opening another, Git history
for instance, closes this one, so closing that one goes back to the conversation.

- **The screen is Ghostty's.** `libghostty-vt` (Ghostty's VT core, built from source by Zig 0.17: `brew install zig`)
  parses what the shell sends, answers its queries (device attributes, size reports) and encodes keys for the modes
  the shell asked for (application cursor keys, bracketed paste, modifyOtherKeys, the Kitty keyboard protocol).
  Rune's `grid` draws it, rebuilding only the rows Ghostty marks changed. Colours are the theme's: `ink`, `sunken`,
  `accent` for the cursor, and `Theme::ansi` for the ANSI sixteen, as web's `terminal-theme.ts` maps them. The type
  is web's: `JetBrainsMonoNL Nerd Font` Light 14.5, else `JetBrainsMono Nerd Font`, else the app's JetBrains Mono.
  The icons (Private Use Area) fall back to `assets/SymbolsNerdFont-Regular.ttf`, Nerd Fonts' Symbols Only v3.5.1
  built into the app, so a phone or tablet without a Nerd Font installed (iOS sees only its system fonts) still
  draws lazygit's and nvim's icons. Rune parses it only once a line holds such an icon.
- **A tab is attached while the page shows it**, as web mounts only the tab on screen: once the page has measured
  its room, so the screen comes back at the size it is shown at, and again each
  time it is shown, so the shell takes this device's size back and a full-screen program redraws for it. The page
  comes back to the tab the folder showed last on this device. A reader thread long-polls `read` with a 10-second
  `wait` (the client's requests time out at 15) and a writer thread sends keys and sizes in order.
- **The device in use has the size.** Every answer says the size the shell has (`cols`, `rows`); when another
  device's page resized it, a key, a paste, a press or the window coming to the front gives it this page's size
  back. So does `open`'s answer, when the page was measured again while it was on its way.
- **Keys** go to the shell except `⌘` chords on macOS; `⌘V` or Ctrl+Shift+V pastes, `⌘C` or Ctrl+Shift+C copies the
  selection, `⌘F` or Ctrl+Shift+F finds (`⌘` only on macOS). Ctrl alone is the shell's: Ctrl+V is its quoted
  insert, not a paste. A Ctrl chord goes by the physical key, so on another layout Ctrl+С is still `^C`. The input method works at the cursor (dead keys, CJK, dictation,
  a phone's keyboard); a multi-line commit goes in as a paste. A held key repeats: on macOS the half registers
  `ApplePressAndHoldEnabled = NO`, so the accent popup is off app-wide (the composer too) unless the user set it. The screen's key starts with the SDK's `OWN_KEYS`, so
  [Hotkeys](../hotkeys/README.md) leaves it every key but its prefix and the key after it: the prefix twice sends it
  to the shell.
- **The pointer.** A press and drag selects, two clicks a word, three a line, Option (Alt) a block; the selection
  is filled in `raised`, web's selection colour, and copied when the button is let go. `⌘`-click (Ctrl-click elsewhere) opens the link under it: the
  program's own (OSC 8), else an `http(s)://` address written there, across the rows it wrapped onto. A program that
  reads the mouse (nvim's `mouse=a`, htop) gets presses, drags and the wheel; Shift selects anyway. Otherwise the
  wheel scrolls the scrollback, or sends arrow keys to a full-screen program; a finger scrolls the same way.
- **Find** is a bar under the tabs: Ghostty's search over the screen and its scrollback (ASCII letters in either
  case), the hits on screen tinted in `warn`, the picked one selected and scrolled to, "k of n", Enter or the up
  arrow for older, the down arrow for newer, Escape or `×` to close.
- **A phone's key row** under the screen, while a finger drives the window: Esc, Ctrl (held for the next key), Tab,
  the arrows, `|`, `~`, `/` and `-`. A press on it gives the keyboard back to the screen.
- **Where folders are listed.** A folder with tabs shows the terminal icon and their count on its header in the
  session list; a press opens the page on its last tab shown, or its oldest. The home page lists them under
  Terminals, a row per tab. A folder's and a session's menu have "New terminal". Each opens the folder's session
  (the open one when it works there, else the folder's newest) and the page. The folders are read every 3 seconds
  (`folders`). The command `extension.terminal.open` is the header button's, for Hotkeys' `prefix+t`.
- **Close** asks `state` first and shows web's question when a program other than the shell runs; the folder's only
  tab goes with its shell and closes the page; a stopped shell offers "Start a new shell".
- **Unlike web**: the folder icon opens the page at once, with a mouse or a finger, where web lists the tabs on
  hover or tap first; the home page's group is under the sessions, not in a column beside them. Mouse motion with
  no button held is not reported (any-event tracking, 1003).

## Limits

- Nothing outlives the server: a restart loses every shell, and an extension reload kills them.
- A session uses the folder's terminal once any of its calls reached the server, the header's count
  included. A session in the folder that was never shown in this process does not keep the shells: when
  every session that did is deleted, they end.
- A session moved to another folder (`setSessionCwd`) sees the new folder's tabs, but still counts as
  a user of the old one until it is deleted.
- Two pages on one tab share its size: the last one to resize wins, and the other wraps to it.
- A shell keeps running after its page closes, until Stop, Close, its own exit, an extension reload
  or the deletion of the folder's last session.
- There is no key row for a phone keyboard.
