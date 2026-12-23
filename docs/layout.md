# Layout

Flush panels, one 1px rule between them, and one flat status bar underneath. Brutalist on purpose:
no gaps, no rounded corners (there is no `--radius-*` name), no shadows on the shell. A shadow belongs
to what floats over it: menus, popovers, tooltips, toasts, dialogs (`shadow-float`).

```text
┌────────────────┬───────────────────────────────────────┬────────────┐
│ Sessions       │ Session name            ⎇ branch       │ (Settings  │
│ 264px, drag    ├───────────────────────────────────────┤ sheet over │
│ folders, rows  │ transcript  (the only scroller)        │ the app,   │
│                │                                        │ 360px)     │
│                ├───────────────────────────────────────┤            │
│                │ composer                               │            │
├────────────────┴───────────────────────────────────────┴────────────┤
│ ● ready  ~/project  ⎇ main          model            ↑in ↓out · $cost ⚙ │
└──────────────────────────────────────────────────────────────────────┘
```

The roles, top down: the conversation `canvas`; the sidebar, the right panel, the settings sheet and
the status bar `panel`; anything inside that must stand out (`raised`): the selected session row, a
person's message, a hover on a control. Regions are separated by one `edge-soft` rule on the side
they share: `border-r` on the sidebar, `border-l` on the panel and the sheet, `border-t` on the
status bar. See [theme.md](theme.md).

A box inside a region (a card, a code block, a dialog) wears one frame — a square 1px `edge-soft`
border, and the fill its job picks — and a pane's header is one row: a title on the left, its actions on the right, a rule under it. Both
are named once, in `web/src/ui/pane.tsx` (`PANE`, `PaneHeader`); positioning, width, drag and
animation stay with the caller. The transcript's header and a page's are the other row: the two-line
`min-h-header` with `py-0.5`. Below `lg` the transcript's header puts its line and its items on a
second row under the title, because a phone has no width for all three side by side.

## Home

`/` is the home page, in place of the conversation and composer: every session from every folder
that is not archived, under `Working`, `Not viewed`, and `Recent` (the newest 20). A row shows its
mark, title, folder and time. Extensions' groups (`home`) fill a column to the right of them, under them on a phone; with none to show the sessions stay centred. `?session=N` is a session; moving between them adds a history step,
so Back returns home. There is no router: two places do not need one, and these are the links
pushes already send. See [sessions.md](sessions.md#home-status-bar-notices).

## Sidebar

- **Top**, one row: the app icon at the left edge, which goes home, `Sessions`, the extensions' list
  filters (`sessionFilter`), the archive switch and search, a rule, then new session and the collapse button. The `+`
  (new session) button opens `FolderPicker`: it browses the server's folders
  (hidden ones optional), lists recent folders and favourites (kept through `/api/favourites`), and creates a
  session in the folder you open.
  `FolderPicker`, the model menu, and the attachment preview are all `Dialog` modals
  (`components/ui/dialog.tsx`): Escape closes them, focus stays inside and returns on close. The
  parent owns `open`; each modal calls `onClose`. Below `lg` the sidebar is a full-screen `Sheet`
  (`components/ui/sheet.tsx`, the settings sheet's primitive), a modal like the rest: Escape closes
  it, focus stays inside, the conversation behind it is hidden from assistive technology.
- **`FolderPicker` keys**: the picker opens on the parent of the session's folder, with that folder's
  own row under the caret: Up/Down walk its siblings, Right goes into it, and Enter starts the new
  session in the folder the current one works in. The root has no parent — the picker lists `/`
  itself, picks no child, and Enter starts there. A current folder its parent's list does not show —
  hidden, or kept out by an extension's `omit` — keeps a row of its own anyway, under the caret. A
  parent that cannot be read is no place to pick from: the picker browses the current folder instead.
  The caret is the selection — Up/Down move it inside the list it is in
  (left: Home, Computer, favourites, recents; right: the folder's subfolders). Tab crosses from the
  left list to the right one; there it follows the normal focus order, and Shift+Tab returns left.
  On the right, Left goes to the parent folder and Right into the one under the caret. Going into a
  folder puts the caret on its first subfolder; coming back up puts it on the row of the folder it
  came from, and only a folder that row is not in the list leaves it on the first one. An empty
  folder focuses the pane itself.
  Enter, and the Open button alike, start a session in the highlighted row, or in the folder on
  screen when no row is highlighted (`web/src/shell/folder-picker/folder-picker-keys.ts`). `Ctrl+A` then `C` opens
  this picker (`session.new.pick`); each extension's option in the footer is asked about that same
  folder.
- **List**: one group per folder, then a row per session: a state dot (idle `faint`, working `warn`), the
  title, and how long ago its newest run started (`now`, `5m`, `2h`, `3d`, then a date). The title is the
  first thing that was asked, cut at 80 characters; a session with no known time shows none. A folder
  that is a git worktree has its sessions in the group of the folder it belongs to. Sessions with no folder
  are last, under `no folder`.
- **Folders**: a header with a fold chevron, the folder's icon, its name and the count of its sessions, then what extensions put there (`sidebarFolder`) before the `⋯`.
  A group shows its five newest sessions, indented under the header; `N more` opens the next five with the same motion as the fold,
  and `Less` goes back to five; they share the width of the rows. The open session is always reachable: its page opens by itself, and
  while searching every hit is open. A folded folder with a working or unseen session shows that session's
  mark on its header. Pressing the header folds it; dragging it (a mouse moves 8px, a finger rests 250ms,
  so a click and a scroll stay what they are) reorders the folders. The `⋯` menu starts a new session in the folder and opens it, renames the folder (a name
  shown instead of its own; the folder on disk is untouched, an empty name goes back), colours its icon
  with one of the eight `tag-*` hues, and moves it up or down for those who cannot drag. The order, the
  folds, the names and the colours are kept on the server: `GET`/`PUT /api/folder-layout` read and replace
  `data/folders.json` (`{ order, collapsed, folders: { [path]: { name?, color? } }, sections: { [id]: { name } } }`), and the sidebar reads
  it again when the tab comes back to the front, so a phone and a computer show the same list. A folder
  `order` does not name goes first, worked in last first. How many pages each folder has open is the
  browser's own (`localStorage`, `sidebarFolderShown`). `shift+left` / `shift+right` step through the rows
  as they are drawn, across folders, skipping what is folded or still behind `more`.
- **Sections**: a section is a heading in `order` (`section:<id>`); the folders after it, up to the next one,
  are its own. The folders above every section, with `no folder` last of them, are the ones being worked on:
  a new folder lands there. Pressing a section's heading folds all its folders; the heading keeps the count of
  its folders and, folded, the mark of a working or unseen session under it. A folded section still shows the
  folder of the open session, and while searching nothing is folded. A folder joins a section by being dragged
  under its heading, or by `⋯` → Section (None, a section, or New section, which opens the new heading's name
  field). Dragging the heading moves the whole section, its folders with it, among the other sections; it lands
  only between sections, never inside one. Its own `⋯`
  renames it, moves it with its folders past the next section, and removes it: only the heading goes, its
  folders join the section above. A filter or the archive hides a section it found nothing in; without one an
  empty section stays, as a place to drop.
- **Started from another session**: a session with `parent` (the one it was started from) is not a
  row while that parent is in the full session list, whatever the folder, archive or search
  filter. The folder counts, the group counts and the search follow the rows shown. When such a
  session is open, its parent's row takes the open row's background and `aria-current="true"`. A
  child whose parent is not in the list stays a row, so nothing becomes unreachable. Everything
  else (status bar, toasts, unseen, the home page, recent folders) still reads the full list.
  The rule is `web/src/lib/session-nesting.ts`.
- **A parent whose started sessions work**: while a session is not working itself and at least one
  session started from it is (`workingChildren` over the full list), its row shows the animated
  working mark in the agent colour (`text-agent`) instead of the idle or unseen mark. The mark's
  tooltip and label say `N agents working` (`1 agent working` for one). When the session works
  itself, the usual working mark stays; with no working child the unseen dot is as before. The row
  has no submenu: the status bar's popover has that.
- **Rows are links** (`?session=N`): a plain click opens the session in place, a modified or middle
  click opens it in a new tab.
- **Where the time comes from**: the `app.clock` document of each conversation (`activeAt`), set when
  the session is created, when any of its runs starts (a person's message, a subagent's task, an
  extension's input), and on every message a person sends into a run already under way. A session
  older than the document takes the start time of its newest message once, then keeps it.
- **Width**: 264px to start. Drag the right edge, or focus it and press `←` / `→` (16px a step),
  to set it between 204px and 464px, never past 40% of the screen. The width is kept in
  `localStorage` (`sidebarWidth`); a double click on the edge puts it back to 264px.
- **Under the list**: extensions may add an area with its own height (`sidebarBottom`, see
  [extensions.md](extensions.md#under-the-session-list)), with a drag handle between it and the list.
- **Search** (the magnifier in the header, or `session.search`) is a fuzzy search over the titles of every
  folder's sessions and the names their folder headers show, so "api fix" finds "Fix login" in `api`;
  hits picked out in both, grouped by folder, folded folders opened; Escape closes it and gives the focus back where it was.
- Hidden below `lg`, where the conversation takes the screen. There, the panel icon in the
  conversation header opens the list as a full-screen sheet; choosing a session closes it.

## Conversation

- **Header**: the session title, the `title` slot in a small line under it (the branch badge of
  `extensions/git-branch`, from `sm`, and the worktree badge of `extensions/git-worktree`), the
  extensions' `header` items. The folder is the sidebar's. One "Extensions" button
  at the right of this row toggles the right sidebar: its top row is a tab strip, one tab per extension
  panel and then one per page. A panel tab shows the panel there; a page tab opens the page in place
  of the conversation, under the same strip, and the sidebar closes.
- **A panel may fill the conversation**: the right drawer becomes the same box a page takes —
  everything but the sidebar and the status bar — while the transcript and composer stay mounted
  behind it, hidden and inert, and the panel itself stays mounted too, so a live browser view inside
  it is not reloaded by the move. It is a mode of the panel, not a route: the address does not carry
  it, Escape, the panel's own button, closing the panel and switching session all return it to the
  drawer. The expand button is the panel's own, drawn in its toolbar from `lg` up; below that the drawer
  already covers the screen.
- **A page replaces the conversation**: an extension's page fills the conversation column in place
  of the transcript and composer, with its own header row: the extension tab strip (the page's tab
  active), a close button that always returns to the conversation, and — only inside a sub-location — a back arrow to its parent.
  The sidebar and the status bar stay; the right sidebar is closed. The transcript and composer stay mounted
  behind it, so a draft, the scroll position and a running answer survive. `?page=` in the address is
  the page and `&sub=` its own place inside it; Back returns to the conversation. The frame focuses
  its active tab on arrival, the page's own layer takes focus when it shows a detail, and closing
  returns focus to the composer. The page's body
  does not scroll by itself: the page owns its one scroll.
- **Transcript**: the one scroll container, centred at `--chat-width`: the Width setting in the
  Appearance dialog, `comfortable` (46rem, the default), `wide` (72rem) or `full` (`web/src/lib/width.ts`).
  The composer follows the same width, so their edges line up.
    - **What is loaded**: the event stream carries a window of the newest 50 to 100 entries; the
      entries before it are asked for as the reader scrolls up. Within 240px of the
      top, `web/src/lib/conversation.ts` calls `/api/history?before=<oldest id>`
      ([server.md](server.md)), and the page is added in front. The spinner (`earlier messages`)
      sits at the top of the transcript and sticks there while a page is on its way. The scroll
      position is kept by measuring the height before and after a page that arrives in front: the
      words the reader was looking at do not move. Nothing is asked for once the first entry is on
      screen, and nothing the server rewrites can take loaded entries away: the list is an upsert by
      id (`web/src/lib/conversation-state.ts`).
    - **Where a compaction cut**: a line across the transcript with a filled `raised` pill on it —
      layers icon, `earlier messages were compacted`, chevron — and the summary the model was handed
      under it (folded, opened by a tap). No count: what a person wants to know is where the cut is
      and what was kept, and a number above it is only true once the start of the conversation is on
      screen, which after a fresh compaction it is not.
    - **While a compaction runs**: there is no entry yet, so the same pill sits at the end of the
      transcript — `compacting earlier messages` and a spinner, nothing to open. That is exactly where
      the marker lands when the summary commits, so the spinner turns into the mark in place. It comes
      from the harness's live document (`pi.live.compactions`, projected as `live.compacting`), which
      covers a `/compact` as well as the threshold compaction a run does on its own.
    - **When it fails**: an attempt waiting to try again says `compaction failed, retrying` in the `warn`
      tone and keeps its spinner; one that gave up turns the pill `danger`, `compaction failed`, with the
      error under it. The red pill stays until a compaction succeeds — the harness keeps the failure until
      then, and it is true: what came before is still what the model is sent. The pill is a role, not a colour's meaning: filling it with `accent` or `warn` would
      read as "live" or "broken", and a compaction is neither. The messages above it stay on screen:
      they are the conversation, they are just no longer what the model is sent. The mark is
      `pi.compaction`'s entry, projected as `kind: "compaction"` and placed by `turnsOf`.
    - **While the model's attempt waits to be retried**: a `warn` pill at the end of the transcript,
      `model failed, retrying in 12s`, counting down, with the error in its hint. It comes from
      `pi.live.generation.retry`, projected as `live.retry`, and goes when the next attempt starts.
    - A person's message: a full-width `panel` block with a `stripe` of `accent` down its left edge,
      not a right-aligned bubble. Its recorded time appears at the bottom right as `HH:mm` in the
      browser's local time zone, beside the content rather than on a separate row. The shared shadcn
      tooltip shows the local date and time as `DD.MM.YYYY, HH:mm:ss` on hover or keyboard focus.
      Older messages without a recorded time show no clock. What it carries is a chip:
      a 28px picture, a name and a weight, and a click opens the picture in the viewer. Not full width
      in the message: a photo that size pushes the answer it is about off the screen, and the viewer
      is one click away. A tool's pictures under an activity line are chips too.
    - **The viewer**: a `Dialog` that fills the screen (a card, up to 72rem, from `sm`) with the
      picture fitted inside it: 1× to 8× from there, the wheel or a trackpad pinch on a desktop and
      two fingers on a phone, a drag to move it, and a double click or tap back to whole. The space
      the picture does not fill is a button that closes the viewer — on a phone that is most of the
      screen. Arrows and `ArrowLeft`/`ArrowRight` step between the pictures of one message without
      wrapping, and a new picture starts whole. The zoom is `react-zoom-pan-pinch`;
      `web/src/ui/lightbox.tsx` is the viewer, opened from `web/src/ui/attachments.tsx`.
    - **Quoting an answer**: words selected inside an answer bring a `Quote` button past their
      right corner, off the end of the line, with the buttons extensions add beside it
      ([Buttons on a selection](extensions.md#buttons-on-a-selection)); a tap on `Quote` takes them to the composer, where they wait as a
      `panel` card with a quote mark in its corner, above what is being written. A quote is the
      message's own leading blockquote (`web/src/lib/quote.ts`): it reaches the model as `> …`, the
      sent message shows one card per quote, in the same order, above the person's words, and the
      raw `>` never appears. Only an answer is quotable — not the activity line, not a person's own
      message.
    - An answer: plain prose at 15px, no card, no name. Above it, one mono line of statistics:
      `model · level` on the left, `↻cached% · ↑context ↓output · $cost · time` on the right (the
      turn's newest prompt, how much of it the provider served from its cache, and output and cost
      summed over its responses); it ticks while the run is live. The arrow is left out when nothing
      was cached.
    - Thinking and tool calls between two of Pi's words fold into one activity line
      (`Thought, read 2 files and ran 1 command · 1 failed · 12s`), across answers, closed by default.
      A `git commit` among the calls is its own word (`Ran 2 commands and committed`) and is not
      counted among the commands.
      Opened, it is a timeline: a line per step with its status, name, subject and time; a step opens
      to its arguments and output. The grouping is `web/src/lib/turns.ts`, after Pi Pocket's `turns.js`.
      A code mode script's own calls (`calls` of its result, or of `live.tools` while it runs) are steps
      too: the activity line counts them as if Pi had made each one, the script's line says what they
      did (`read 1 file and ran 2 commands`, `1 failed`), and opened it is their timeline with the
      script folded under `script`. A nested call keeps no output or diff: its line shows its
      arguments, status, time and error.
      An opened `edit` is a diff card (`details.diff` of its result, line numbers, the changed words
      marked); an opened `write` is its file as a highlighted code block. The card and extension diff
      lists share Pierre, theme roles and layout through `web/src/ui/diff/`. `web/src/lib/diff.ts`
      adapts the numbered tool output to a partial unified patch; Pierre owns parsing, word changes
      and layout. Skipped context is not reconstructed, and the server's truncation notice stays
      below the card. Display diffs do not carry EOF newline metadata. Malformed input or a failed
      renderer keeps the original text visible. The renderer loads only when the card opens; summary
      counts need neither Pierre nor Highlights. Cards stay in the transcript's scroll, while diff lists
      own a bounded, virtualized viewport. Appearance's layout applies to both; viewers narrower than
      560 px use Unified without changing the saved choice.
- **Composer**: `sunken` card, textarea grows with its content from 2 to 10 lines (including wrapped
  lines), then scrolls internally. Native CSS `field-sizing: content` also shrinks it when text is
  removed or sent. `Enter` sends, `Shift+Enter` breaks the line. A command typed in the box
  (`/compact`, `/new`, `/model`) is run instead of sent and never enters the transcript: `/new` opens a new
  session in the folder this one works in, `/model` opens the model menu. `/` opens a list of the commands and the session's skills,
  narrowed as you type, walked with the arrows and taken with `Enter` or `Tab`; a picked skill or
  `/compact` is inserted and the list closes; a picked `/new` or `/model` runs at once. A `/` typed
  anywhere else in a draft opens nothing (`web/src/composer/completion/slash-trigger.ts`). An extension can
  ask for the list with `openSkillPicker(sessionId)` from `@/sdk/composer.ts`: on an empty draft that is the
  `/` list; on a draft with text the box shows `/ ` in front of the draft and lists the skills only, filtered by
  the word typed after the `/`. A pick puts `/skill:name ` in front of the draft (the server expands a skill only
  at the start of a message); Escape, blur or an edit that removes the leading `/` gives the draft back as it
  was, and `Enter` never sends the `/ …` text (`web/src/composer/completion/skill-picker.ts`). While a run is
  live, Stop appears beside Send and a row of **Steer / Queue / Interrupt** says how the message goes:
  after the current tool round (`whenBusy: "steer"`), after the answer (`"followUp"`), or now (abort,
  then send; it goes back to Steer after one use). Messages waiting in `pi.inbox` are cards above the
  card (`web/src/composer/queued.tsx`): a `raised` card with a 3px stripe, `accent` for Steer and
  `info` for Queued, the mode and what it waits for, the text clamped to two lines (a tap opens it),
  the names of its files, and two buttons. ✕ withdraws it: the agent never reads it. ✎ withdraws it
  and puts it back in the composer with its mode and its files, so it can be changed and sent again;
  a draft already there stays, and the message goes below it as one more paragraph. Stop and
  Interrupt do the same for every message a person had queued, since they take them out of `pi.inbox`. The card shows
  the entry the input will be placed as, so a `/skill:` message comes back as the command, not as the
  instructions it expands to. The model chip opens `ModelMenu`: a search over the scoped or all models, with a thinking
  level. Picking one calls `POST /api/agent` for the open session; "make default" calls
  `POST /api/default` for new sessions.

## Settings

The gear at the right end of the status bar opens a sheet from the right edge, over the app: the
sidebar and the conversation keep their width, a scrim (`sunken` at 70%, the dialogs' own) dims them,
and a click on the scrim, `Esc` or the close button closes it, and focus returns to the gear. The gear
stays raised while the sheet is open. The sheet is 360px wide from `sm` up, over the status bar too;
below `sm` it fills the screen. It is a `Sheet`
(`components/ui/sheet.tsx`, over the dialog primitive) that is unmounted when closed, so its sections
read afresh at each open. The first section shows the session's model and folder; the switches of the
extensions that declare `meta.toggle` follow; then the extensions' settings sections sit under group
headings (Agent, Device, Other) as accordion rows, closed by default; the rows left open are kept per
device ([extensions.md](extensions.md)). A section can be split into subsections: its open row then
lists them as indented accordion rows of their own. Under them is a footer row of icon buttons: a
puzzle ("Extensions") that opens a modal to turn extensions on and off
([extensions.md](extensions.md)); a palette ("Appearance: theme") that opens a modal with one card per
flavour ([theme.md](theme.md)), the transcript width, and the diff layout; Restart, which asks
`POST /api/restart`; and Rebuild, which asks `POST /api/build` ([running.md](running.md)). Both
modals are full screen below `sm` and a centred card
from `sm` up; their content scrolls.

## Status bar

One bar across the bottom, always visible, for the state of the app; what one conversation used sits
under the composer, and its branch beside its title.

| Field            | Source                       | Shown when                  |
| ---------------- | ---------------------------- | --------------------------- |
| state            | `pi.live.run` and the stream | always                      |
| 5-hour limit     | `extensions/usage-limits`    | end slot                    |
| warm             | `extensions/keep-warm`       | end slot                    |
| extension fields | `status` export of a folder  | only with that extension on |

The state is a button: after it, how many other sessions work (`· 2 working`) and finished unseen
(`· 1 new`), counted from the session list stream ([sessions.md](sessions.md)). A click opens a menu above it: the open session
first, on `raised`, then the working and the unseen ones (`sunken` under the pointer), each a link
that opens it, then `All sessions` for the home page.

The bar has three slots (`start`, `center`, `end`) that extensions fill. Below `sm` the `end` items are
hidden. On a coarse pointer (a finger) the bar is taller and a bar control gains reach around its square
(`REACH` in `components/ui/button.tsx`), except a row's own menu button, which sits inside a link.

## Under the composer

One centred line under the composer card, about the open conversation: the `composer` slot. The
context meter (`extensions/context-meter`), then the fields (`cache` from `extensions/cache-hit`,
`tok/s` from `extensions/tokens-per-second`), then `↑in ↓out · $cost` from the `pi.usage` document.
It never grows a second line: what does not fit wraps out of sight whole, so on a phone the last ones
go first.

## Notifications

The app root mounts one `Toaster` (`web/src/components/ui/sonner.tsx`, over Sonner); any file imports `toast`
from `web/src/lib/toast.ts`. It is core UI, not an extension: a notice must survive closing a sidebar or
changing session. Sonner owns animation, stacking, announcements, timeout pausing and reduced motion; its
own skin is off, and the wrapper uses only theme roles, light flavours included.

- **Bottom centre**, above the mobile safe area: plain notices, closed after three seconds or by hand. Undo on
  an archive lasts four. Failed writes never show success.
- **Top right**, below the panel headers, six seconds: a session's own notice, with its title and a line
  about it. A click anywhere on it opens that session. These arise when another session's run ends
  (`extensions/finished`) or when an extension has something to say about a session (`host.notify` with
  `session`, such as a bash command killed by its timeout). The session on screen gets none: its transcript
  already says what happened.
- Session notices ride the session list stream, which every tab holds whether or not it shows a session, so
  a tab on the home page hears about a session it is not looking at ([sessions.md](sessions.md#live-state)).
  A notice about the app itself, such as an extension that reloaded, keeps to the conversation streams and
  the bottom centre. `web/src/lib/notice.ts` decides which, `web/src/shell/session-alert.tsx` draws; each
  toast has an id, so dismissing one never dismisses the ones beside it.

## Stacking

`lg` (1024px) is the line. Wider: three panels, the drawer inside the row. Narrower: the sidebar
goes, the drawer becomes a full-screen overlay, the header drops the branch.
