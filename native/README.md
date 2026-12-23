# native

A second client of the server's HTTP API, beside `web/`, written in Rust on
[Rune](https://github.com/anomalyco/rune): one GPU-rendered UI from the same code on macOS, on
an iPhone and on an iPad. It is a prototype: today it lays out the web shell's frame (the session list beside the
conversation, or over it as a full-window sheet on a phone, a status bar, a home page), keeps the session list live
from the server, follows the open session's transcript live, and sends to it from a composer.
The server is unchanged; this folder only ever talks to it over HTTP and SSE.

## Running it

```bash
cd native
cargo run                               # a window on this Mac, reading http://127.0.0.1:8788
PI_DURABLE_REMOTE_URL=https://… cargo run   # also a second server, used when the local one is down
cargo run -- --snap target/window.png --scene sample   # headless PNG of sample rows
cargo run -- --snap target/phone.png --scene drawer --size 390x844   # the phone's session list
cargo run -- --snap target/home.png --scene home       # the home page: working, not viewed, recent
cargo run -- --snap target/status.png --scene status   # the status bar's fields, and the one under the title
cargo run -- --snap target/working.png --scene working # the menu under the status bar's state
cargo run -- --snap target/collapsed.png --scene collapsed   # the sidebar folded to its rail
cargo run -- --snap target/resized.png --scene resized # the sidebar dragged wider
cargo run -- --snap target/alert.png --scene alert     # another session's notice, at the top right
cargo run -- --snap target/settings.png --scene settings   # the settings sheet: session, switches, server addresses
cargo run -- --snap target/extensions.png --scene extensions   # its Extensions dialog (also extensions-found, a search)
cargo run -- --snap target/appearance.png --scene appearance   # its Appearance dialog: flavour, width, diffs (also appearance-latte)
cargo run -- --snap target/server.png --scene server   # an address that cannot be saved
cargo run -- --snap target/folders.png --scene folders # folders and sections, a hue, "4 more", a worktree, marks
cargo run -- --snap target/row-menu.png --scene row-menu   # a session's menu (also folder-menu)
cargo run -- --snap target/rename.png --scene rename   # the rename form (also delete, undo)
cargo run -- --snap target/search.png --scene search   # a search, with what matched picked out
cargo run -- --snap target/folder-picker.png --scene folder-picker   # New session: pick a folder
cargo run -- --snap target/latte.png --scene latte     # the light flavour
cargo run -- --snap target/older.png --scene older     # the room above a transcript with older entries
cargo run -- --snap target/loading.png --scene loading # a session whose stream has not answered yet
cargo run -- --snap target/tools.png --scene tools --size 1100x2300   # every kind of tool body, an edit's diff, pictures
cargo run -- --snap target/split.png --scene split --size 1100x1500   # the same, edits side by side
echo '{"events":[{"t":0.1,"type":"drag","key":"t1:r0","dx":120,"dur":0.2}]}' > target/quote.json
cargo run -- --scene quote --script target/quote.json --out target/quote --frames 45 --every 44   # a drag over an answer: the Quote button
cargo run -- --snap target/modes.png --scene modes     # a run going, the menu of send modes open
cargo run -- --snap target/queue.png --scene queue     # messages waiting, and the composer's status line
cargo run -- --snap target/retry.png --scene retry     # the model failed: the countdown to its next attempt
cargo run -- --snap target/script.png --scene script   # code mode scripts: their calls as steps, a script folded
cargo run -- --snap target/attach.png --scene attach   # files uploading, up, and failed
cargo run -- --snap target/attach-menu.png --scene attach-menu   # the attach menu iOS has: photos or files
cargo run -- --snap target/drop.png --scene drop       # files dragged over the window
cargo run -- --snap target/notice.png --scene notice   # a toast over the composer
cargo run -- --snap target/slash.png --scene slash     # a `/` typed: the commands and the skills
cargo run -- --snap target/mention.png --scene mention # an `@` mention: the files that fit it
cargo run -- --snap target/picker.png --scene picker   # the model picker, its scoped tab
cargo run -- --snap target/picker-all.png --scene picker-all   # its all tab, another model marked
./build.sh iphone                       # release build, signed, installed and launched on the paired iPhone, over Wi-Fi or the cable
./build.sh ipad                         # the same on the paired iPad
./build.sh iphone --no-install          # build, bundle and sign only: no device needed
./build.sh sim                          # build for the booted iOS Simulator (an iPad), install and launch
./build.sh mac                          # release build, bundled as target/mac/PiDurable.app
./build.sh mac --install                # and copied to /Applications
./build.sh windows                      # Windows x64 build, served on the LAN at :8790 until its page's Stop
./build.sh windows --once               # and stops after the first full download
./build.sh clean                        # delete every platform's debug build (tens of GB), keep release ones;
                                        # run it after a Rune or toolchain bump, which leaves the old copy behind;
                                        # every build does it by itself once target/ passes 20 GB (and cargo clean
                                        # when that is not enough)
./build.sh clean --all                  # cargo clean: everything in target/
```

Headless runs use a virtual clock and do not wait for the network, so a `--snap` without a scene
shows `Loading sessions…`; the `sample` scene fills the list instead.

The first build takes about 40 s; `build.sh iphone`, a release build, about 3 min after a change to `src/`.

## What has been checked

- The same `src/main.rs`, with no platform code, builds and runs on macOS (arm64) and on an
  iPhone 15 Pro Max (iPhone16,2), installed from this Mac over the cable and over Wi-Fi.
- The iPhone reads the session list from `https://<Mac>:5192` (`pnpm preview:phone` with mkcert's
  certificate) through the OS's TLS.
- `--snap` renders the window headless; Rune's `--tree`, `--script` and `--scene` work the same way
  and are how an agent checks a screen without opening it.
- `cargo fmt --all --check` and `cargo clippy --workspace -- -D warnings` pass. `pnpm check` and `pnpm test` do not
  look at this folder.

Not checked yet: Android, running on Windows (the Windows x64 build cross-compiles here), and what `Platforms` below lists as not tried on an iPad.

## Decisions

- **Rune, pinned to one `dev` revision** in `Cargo.toml`. Rune is pre-release, its API moves fast,
  and it takes no pull requests. Bump the rev on purpose, and read its `CHANGELOG.md` when you do.
- **Rust 1.99.1**, in `rust-toolchain.toml`, because Rune's own toolchain file pins it. Cargo 1.98
  cannot read Rune's manifests: `` `default-features = false` cannot override workspace's
  `default-features` `` surfaces as `no matching package named 'rune' found`. Bump the channel
  together with the Rune rev. The file also lists `aarch64-apple-ios`, so rustup installs that
  target by itself.
- **Windows builds cross-compile on this Mac** with `cargo-xwin` (`cargo install cargo-xwin --locked`), which
  fetches the MSVC CRT and Windows SDK libraries once (about 1 GB in `~/Library/Caches/cargo-xwin`); the link is
  Rune's `rust-lld`. The terminal's `libghostty-vt` is built by Zig as `x86_64-windows-gnu` (a `ZIG` wrapper
  `build.sh` writes): Zig finds MSVC's headers and SDK only on Windows, and the archive imports nothing MinGW-only,
  so the MSVC link takes it. `build.sh windows` serves the `.exe` over plain
  HTTP on `0.0.0.0`: anyone on the LAN can fetch it or press Stop. The app on Windows reads the server address from
  Settings, so it needs the Mac's LAN server (`pnpm preview:phone`) with mkcert's CA trusted in Windows' store.
- **iPhone builds go through Rune's `scripts/ios-app`**, taken from the checkout Cargo already
  fetched (`cargo metadata`), not from a clone. `ios-app` looks for the binary in Rune's own
  `target/`, so `build.sh` builds with Cargo first and passes the binary with `--binary`.
- **Signing borrows Xcode's team profile.** There is no Xcode project for this app. Xcode makes a
  provisioning profile only for a project it runs, so a throwaway iOS App project with the same
  bundle id (`dev.vantuh`, the default `BUNDLE_ID`) is run on the device once; `build.sh` then
  takes the newest unexpired profile for that id from
  `~/Library/Developer/Xcode/UserData/Provisioning Profiles`, signs with the certificate the profile
  names (by SHA-1), and uses the profile's entitlements minus the wildcard `keychain-access-groups`.
- **iPhone builds put `/usr/lib/swift` on `@rpath`** (`.cargo/config.toml`). The iOS SDK's CoreMedia
  links `@rpath/libswiftCoreMedia.dylib`; without the rpath the app dies at launch with
  `dyld: Library not loaded: @rpath/libswiftCoreMedia.dylib ... no LC_RPATH's found`. To see why an
  iPhone launch fails: `xcrun devicectl device process launch --console --device <UDID> dev.vantuh`.
- **The UI is one `view(&State)`** for every screen size: phone, tablet and desktop differ by width,
  not by code path. `src/shell.rs` follows `web/src/app.tsx`: from web's `lg` breakpoint (1024 pt)
  the sidebar sits beside the conversation; below it the conversation fills the window and
  its header's Sessions button opens the list as web's full-window sheet (`side="full"`: the whole window,
  the status bar under it, padded by the safe area), which its X, Escape or a picked session closes. The open session is kept by id, never by row index. The one state is split by
  owner: `src/state.rs` is `State`, `src/stream.rs` the streams and what the threads answer (`Frame`,
  `answers`, `open`), `src/shell/state.rs` the frame's own (sheet, sidebar, menu), and `main.rs` only wires
  them to Rune.
- **The shell** (`src/shell/`, a file per web component):
    - **Sidebar** is `rune-kit`'s `SplitView` on a wide window, which is the resize grip: drag, the arrow keys
      (the grip is a Tab stop, 16 points a step, Home resets), and a double press that resets, all web's.
      The width is 264 by default, 204 to 464 and never past 40% of the window (`sidebar_width.rs`), kept
      in prefs as `sidebar_width`; a smaller window holds the pane under the cap and a bigger one gives the
      saved width back (`Shell::wanted`). Folded (`sidebar_collapsed`) it is a 37-point rail of state marks and
      the button that opens it, beside the `SplitView` whose pane closes on its spring (the list fades out inert, and
      a closed pane has no grip, as web draws no resize handle there); its marks are the list's own
      rows, grouped and paged as the list has them with the headers hidden, in a `virtual_rows` (`sessions::rail_rows`). `SplitView` has no title bar band and no toggle here (`titlebar(false)`,
      `hide_sidebar_toggle()`), and its one hairline is the soft edge (`Kit::c.border_muted`, set in
      `Theme::kit`). Its header is web's: Home, the archive switch, Search, New session
      (which asks for the folder), Collapse in the column or Close in the sheet; the heading shows from 288 points, as web's `@max-2xs`.
    - **Status bar** (`status_bar.rs`, `sessions_status.rs`): 28 points (44 under a finger) with the state of the
      app (working, ready or offline from the list stream, an issue in the danger tone) and, in `Menu`, the
      sessions at work and the ones finished unseen (a row an extension marks is listed, but is neither counted as working nor as
      new, as web's `statusRows`); the server's `start`, `center` and `end` fields drawn
      as data by the code the composer's line uses (`ui/status_field.rs`; under `sm` the `end` ones go and a
      `center` one loses its label); the settings gear, which opens Settings.
      The menu's rows are web's `SessionRowContent` (mark, title over folder in mono, age), pressable and
      Tab stops; the arrow keys do not move between them (`Menu` takes only its own items for that).
      "All sessions" is Home, as web's. A field of the `title` slot is a small line under the conversation's
      title.
    - **Settings** (`settings.rs`, `settings/`, web's `settings/`): a sheet from the right edge, 360 points on a wide
      window and the whole window below `sm`, over everything, the status bar too; Escape or a press outside closes it.
      Its sections are web's order: **Session** (the open session's model, as `provider/id` like web's, and its folder), **Extensions**
      (web's switch for each folder `GET /api/extensions` lists with `toggle`; none, no section), then the native-only
      **Server**; the footer holds the Extensions and Appearance buttons and Restart. A switch moves at once, asks
      `PUT /api/extensions/:name` with `{enabled}`, takes the folder the server answers with and reads the list again;
      a refusal puts it back and says the server's words on the folder's row in the dialog, or as a toast when the dialog
      is not open (web's sheet waits for the answer and then reads the list, which comes to the same). A list read while a
      change is on its way is dropped, so it cannot move a switch back. `extensions_dialog.rs` is the dialog (search by
      `fuzzy_match` with the title's weight of web, each row's title, description, installed or not, and its failure); web's
      `details.tsx` pages are React and have no counterpart: a row shows the data the server sends and nothing more, and
      extensions' own settings sections, which are browser components too, leave nothing here. `appearance.rs` is web's
      Appearance dialog: the four flavours as cards each drawn in its own colours (a radio group of buttons with roving focus, kept by hand:
      the user prefers the cards to the kit's `RadioGroup` rows; the keyboard starts on the card in force), and
      `SegmentedControl`s in the kit's look for the width (comfortable 736 pt, wide 1152, full) and the diff layout; each applies at once and is kept in the prefs (`flavour`, `width`,
      `diff_layout`). A flavour is the theme every view reads (`Theme::new`, and `Theme::kit` is one per flavour), the
      window's chrome (`Tx::set_color_scheme`), and the memo versions of the session list and of Markdown carry the
      flavour, which `RUNE_VERIFY_MEMO` checks on a switch in `settings/tests.rs`. A width reaches the transcript's
      column, the composer's and a diff card's room (`Width::cap`); a layout or a width moves the open cards between one
      column and two. **Restart** is `POST /api/restart`: "Restarting. Running work continues after the restart.", and
      web's single "Could not restart. Start the app with pnpm dev or pnpm start." for any refusal, the 409 of a server
      nothing supervises included. **Server** (`server.rs`) edits the two addresses of the section below: it says which
      is in use and whether each answers (`GET /api/health`, 2 s, asked when the sheet opens), checks that each is an
      `http` or `https` URL with a host (an empty remote is none, an empty local is refused), and Save keeps in the
      prefs only the address that was changed (one left alone stays the built-in or the environment's), picks the server
      again (`Servers::reprobe`, the only thing waited for) and opens both streams anew: the old ones are stopped first
      (`stream::stop`: a stopped stream sends nothing once it sees the stop; its socket closes at the next frame,
      heartbeat or the read timeout), and the new ones start once the pick is made, so none is left on the server that
      was; the labels' probes and the extensions list follow. Web's Rebuild button is not here: it builds web's `dist/`.
    - **Home** (`home.rs`) is the page when no session is open: what is working, what is not viewed, and the 20
      most recent, and New session, which asks for the folder as the sidebar's plus does. A session started from
      another has no row anywhere (`folders::sidebar_sessions`); the one that started it shows it at work. While the
      list has not come, the page says why and not that there are none: "The server did not answer. Trying again…" in
      the danger tone, or "Loading sessions…". Its header's Home button is web's mark, `web/public/favicon.png`, drawn as
      two icons (`ui/icons.rs`: the tile and the pi, in Mocha's `base` and `mauve` whatever the flavour, as the picture is).
    - **The session list** (`src/shell/sessions/`, over `src/folders.rs`, web's `session-folders.ts`, `session-order.ts`
      and `session-nesting.ts` on the cases of `test/session-*.test.ts`): folders by `cwd`, a worktree under its
      repository, newest run first, five sessions a folder then "N more" in steps and "Less", a fold per folder, and
      sections that fold their folders. `listing.rs` works the whole list out from the rows, the saved layout and the
      filter, so the grouping, the paging, the folds and the search ranking are tested without a window. The layout (order,
      folds, names, the eight `tag-*` hues, sections) is `GET`/`PUT /api/folder-layout`: `layout.rs` is a state machine
      (`Waiting`, `Held`) that refuses an edit before the stored layout has come, as web does. Writes go through
      `saver.rs`, one thread per kind of write (the layout, the picker's favourites): in the order made, a pile of edits
      as one write of the last, a failure as a toast, and a quit waits for them up to 2 s each (`Sessions::close`, from
      `on_close`). The layout is read at start, when the list stream comes back and when the window comes back to the
      front; an answer is dropped when an edit was made since the read began or a write is still on its way, since what
      it holds is older than what is shown.
      How many sessions a folder opened is kept in prefs (`folder_shown`, web's `sidebarFolderShown`). A row is web's:
      mark (an extension's `mark` held, working, working through the sessions it started in the agent colour, fresh,
      idle), title with the search's hits, age; a mouse shows its `⋯` in the age's place on hover, a finger always has
      it. The rows are a `memo` (its version is the rows' fields hashed, the layout, the query, the archive switch, the
      page counts, the open session, the minute, the flavour and whose menu is open), so a streamed token does not
      build them again (a heading's name being typed is built plainly: a live field inside a kept subtree loses the
      keyboard; and the field opens 0.35 s after Rename or New section is chosen, since a closing menu gives the keyboard
      back to its button and would take it from a field opened at once). Menus are `rune-kit`'s `Menu` sharing one `MenuState`: the list holds only each `⋯`'s anchor
      (`Menu::build_trigger`) and the open menu is mounted at the window's root (`build_overlay`, from
      `sessions::dialogs`), so the clipped, kept list neither cuts it nor paints over it. A session's menu (Rename in a
      `Popover` under the row's `⋯`, which takes the keyboard back; Archive or Restore with an Undo on its toast that
      says "Undoing…" meanwhile; Delete after an `AlertDialog`-style question; each a request that holds the others
      meanwhile; a right press opens it too, which is native only, web has no such gesture), a folder's (New session here, Rename inline with Enter and Escape, Colour, Section, Move up and down)
      and a section's (Rename, Move up and down, Remove section).
    - **Search** is the header's field: fuzzy (`fuzzy.rs`) over a session's title and its folder's name, best first, a
      folded folder opens for its hit, no "more" while something is typed (an open field with nothing in it is not a search, as
      web's `filtering` has it); Escape or the X ends it and the keyboard goes back to the
      button.
    - **Seen**: the open session, when it is unseen and the window has the keyboard focus, is marked
      (`POST /api/sessions/seen`) once, and again when it is unseen again or the window is looked at again.
    - **New session: pick a folder** (`folder_picker.rs`, `folder_picker/view.rs`): the server's disk through `GET
      /api/fs` (the sessions run there; the device's own dialog is not what web does), `GET`/`PUT /api/favourites`
      (a star pressed before the stored list is here does nothing, as web's test has it), `GET /api/health` for where
      a first session starts. `Browse` is the listing machine: `land` drops an answer for a path no longer asked for and
      sends a parent that cannot be read back to the folder it opened on; the rows on screen name the folder before
      until the new one is read (`fresh`), and keys answer nothing meanwhile. Keys, on each row: Up and Down walk the
      list and wrap, Right opens the folder, Left goes up, Tab crosses to the other list and Shift+Tab comes back to the
      row it left, Enter starts a session at the row under the caret (the caret is the selection); the pane takes the
      same keys itself, so an empty folder answers them too. The right list is a `virtual_rows`; the keys of a list
      are worked out when one is pressed. It opens on the folder of the open session, or of the one opened last.
    - **Notices** (`alert.rs`): `extension-notice` frames on both streams. The list's are web's `noticeTarget`: one
      about another session is a toast at the top right whose press opens that session, one about the open session
      is not said (its own stream says it, as a plain toast at the bottom); a notice about no session is not said
      from the list, as web's `app.tsx`. One toast at a time.
    - **Times** (`main.rs`): the clocks of a run tick each second; the ages ("5m") on the home page and in the
      status menu each minute, at the minute's boundary, and nothing wakes while neither is shown. An age past a week is
      a date, "Jun 8", read in the OS's time zone (`rune::time::LocalTime`), as web's is in the reader's, so a session
      near midnight is on the day the reader sees (`format::ago_in` takes the zone, which the tests fix).
    - **A swipe from the left edge** pulls the sheet in below `lg` (`drawer.rs`: 32 points from the edge), on Rune's
      `on_edge_drag`, which only a finger starts and leaves to the content when it first moves down. The sheet follows
      the finger, a drag on the open sheet pushes it back out, and on release it springs open or shut: past a third of
      the window, or flicked, as `rune-kit`'s headless `DrawerState` decides.
    - **Buttons are focusable**, as web's are: `focusable(true)` with `keyboard_focus_only()` (a press does not
      take the caret from the message). Icon-only buttons are `rune-kit`'s `IconButton` (`ui/icon_button.rs`: ghost, muted, a
      toggle is `pressed`), text buttons its `Button` (`ui/text_button.rs`: `plain`, and `primary` in the accent); both are
      pressed by Return and take focus from the keyboard only. Rows set the same properties by hand. A dialog's answers are `ui/text_button.rs`'s `answer`: web's `Button` size, 15-point
      words, medium when filled; `destructive` is web's `bg-danger text-canvas`.
- **Both lists are event streams on `api::follow`**: `/api/sessions/events` for as long as the app
  runs, `/api/events?session=<id>` for the open session. Each runs on a thread of its own: it reads
  the SSE with `src/sse.rs`, sends each frame through one channel and wakes `poll` with Rune's
  `Waker`; `poll` applies a session's frames only while that session is open. A dropped stream
  opens again after 1, 2, 4, then every 5 s, as web's `stream.ts` does, which also covers iOS
  closing it in the background; both streams send their whole state on connect. A read that waits 60 s (per
  read, not per connection: the server's heartbeat comes every 45 s) is a server that went without closing the
  socket, so the stream ends, the server is picked again and it opens again, on the other server if that is the one
  that answers. The list applies
  frames as web's `session-list.ts` does (`protocol::with_sessions_event`), keeps its rows while
  reconnecting, and shows the error only while it has none. A headless test has no waker and
  opens no stream, so tests never reach a server.
- **`src/conversation.rs` is web's `conversation-state.ts` in Rust**, tested on the same cases:
  entries upsert by id, a reconnect's `hello` keeps older entries, and a `live` block's `from` is a
  UTF-16 offset, since the server counts in JavaScript string units.
- **The transcript is web's core transcript.** `src/turns.rs` is
  `turns.ts` (a turn per message or compaction; activity groups that run on across answers until words
  end them; step status `pending | running | done | error | stopped`), `src/step_summary.rs` is
  `step-summary.ts` ("Thought, read 2 files and ran 3 commands", "48 passed · 1 failed"), `src/format.rs`
  is `format.ts`, each tested on web's cases; `src/transcript/` mirrors web's `transcript/` folders, one
  view per file. A turn is built from its own slice of the entries (`turns::spans` says where each
  lives), so the turns are the rows of a `virtual_rows` list: only those on screen are built, and Rune's
  own anchoring keeps the reader's row still when an older page lands above it, which web does by hand
  from `useLayoutEffect`. `ScrollSpec::stick_bottom` is the follow: pinned while the reader is at the
  bottom, let go when they scroll up, pinned again on return (`transcript/tests.rs` drives the wheel and
  checks all three; `Runtime::settle_all` fast-forwards the pin, so those tests only run frames). Folds
  (groups, thoughts, the compaction summary) are Rune's headless `Disclosure`, open by key in
  `State::opened`; opening one keeps its header where it is (`Tx::keep_on_screen`), which is what web's
  letting go of the bottom is for. Markdown is `rune-kit`'s (`markdown` and `syntax` features, same rev as
  `rune`): a finished reply is a `memo`, one still arriving parses only its growing tail. Prose is web's: the body is
  `leading-relaxed` (`text::PROSE`, 15 over 24.375), lists indent 20 with `faint` markers, and a table wraps its cells
  inside the transcript's column, in web's `Table` frame (a soft square border, the panel role under the header, 12 and 6
  around a cell); the column is `MarkdownStyle::text_width`, read from the viewport the transcript reports and part of the
  memo's version, so a resize rebuilds the answers on screen. The clocks of a
  run that goes on tick from `poll` once a second while the session is busy, as the wall time the
  window started at plus `Tx::clock`, so a headless capture is the same on every run.
- **A tool step opens into its body** (`transcript/activity/step_body.rs`, web's `step-body.tsx`): a
  bash command and its output, a file read or written as a highlighted block, an edit as a diff card,
  any other call as its arguments and result, a cut output's note. Plain text scrolls in a block of
  its own past 288 pt; code is drawn through a Markdown fence, so a tool's file and an answer's block
  are coloured by the same `rune-kit` highlighter, each with web's header (language or path, a copy
  button that shows its check for 1.5 s, then goes: a wake from `poll`).
- **An edit is `rune-kit`'s `DiffView`** (`src/ui/diff.rs`). `src/diff.rs` is `lib/diff.ts`'s
  `editPatch` (Pi's numbered display diff to a unified patch, on web's cases), and `rune-kit`'s `parse`
  reads the patch. The card's state is made, keyed by the result entry, when its step is open and its
  result is there, whichever comes later (`fold_with`, then `diff::arrived` from `poll`), not for every
  step that might open, and the view draws it `whole`, stacked in the transcript's own scroll. The prefs key
  `diff_layout` (`unified`, the default, or `split`; Settings' Appearance sets it) picks the
  layout, and split needs a card 560 pt wide as web's `useRoom` measures it (here the column less what is
  around the card, the column held to the `width` setting); a card follows the column's width. Colours are `DiffLook`'s slots set from the roles, as web's `diffOptions` sets pierre's, and a line's tint is
  pierre's own `color-mix(in lab, panel, hue)` (`Theme::tinted`, a Lab mix in `theme.rs` tested against the colours web paints:
  `#323b3c` and `#3f2d3d` under an added and a removed line on Mocha), 20% of the hue in a dark flavour and 12% in a light one.
- **Pictures** (`src/images.rs`): `GET /api/entry-image` for a tool's, `GET /api/uploads` for a
  message's files, fetched and decoded by Rune's `ImageCache` on workers of its own (`fetch_keyed`,
  thumbnails decoded at card size with `fetch_keyed_scaled`). The cache holds its images weakly, so
  `Images` holds the ones on screen and a bounded number of the last ones (48 images and 96 MB decoded,
  least recently drawn first, checked again as each lands, since only then is a picture's weight
  known). A picture opens in `rune-kit`'s `Preview` (zoom, pan, the bar, Escape, a click on the
  backdrop), with previous and next in its bar, over the app's own scrim.
- **Quotes** (`src/quote.rs`, `transcript/selection_quote.rs`): an answer's Markdown is selectable
  and says so through `on_selection_change`; the Quote button is placed by `Cx::selection_rects`, at
  the right end of the words and above them (below when the top of the window has no room). A press
  keeps the selection (`keeps_text_selection`), takes the words to the session's list, and puts the
  caret in the composer. They wait above its field as cards, each to take back, and go out as
  blockquotes in front of the message, which the transcript reads back as cards in the message; a
  quote that was sent is dropped, one added while it was on its way stays.
- **Older entries are one state machine** (`src/paging.rs`, `rune::machine`): `Idle`, `Loading(attempt)`,
  `Failed`, `Exhausted`. The transcript asks when it stands within two screens of its top, from
  `on_scroll_offset_state`, which also fires when a page or a resize changes the range, so a page that is
  too short to scroll still asks for the next. `GET /api/history?session=&before=` runs on `rune::Latest`;
  an answer to an attempt the state no longer holds changes nothing, and a failed page is asked again
  only when the reader scrolls and 2 s have passed, never by the layout the failure caused; a reconnect
  starts over. A hello cut inside a turn starts with an answer keyed `t0`, which the page above re-keys
  by its message: the page's landing keeps the next turn's row where it is (`Tx::keep_on_screen`).
- **The composer is web's sending side** (`src/composer/`, one file per concern as web's `composer/`):
  Return sends and Shift+Return breaks the line, except where the last pointer was a finger
  (`Cx::touch_controls`, web's `(pointer: coarse)`): there Return breaks the line too and ⌘Return sends, the
  field's `return_inserts_newline`. The field is two lines tall when empty and grows to ten (web's `rows={2}` and `max-h-[10lh]`), and a session that is opened gives
  it the keyboard, as web's composer does as it mounts (not when the last pointer was a finger, which would raise the software
  keyboard over the transcript each time); Stop calls `POST /api/abort`, and on the phone the
  composer rides above the keyboard (`cx.keyboard_inset()`). The native client sends no `Origin`, which the
  server's same-origin gate lets through.
    - **Send modes** (`send_modes.rs`): while a run goes, a chevron beside Send opens `rune-kit`'s `Menu` (the
      `menu` feature of `rune-kit`) with Steer, Queue and Interrupt; the button then carries the mode's name and the
      field's placeholder says what it does. The mode is in the body only while a run is going. An Interrupt is for
      the run it was chosen in: it is spent by its message, and Steer returns when no run is going (applied as each
      frame arrives, where web does it while rendering); Steer and Queue stay chosen, as in web. A session switch
      starts on Steer, as web's remounted composer does.
    - **Queue** (`queued.rs`, `queued_actions.rs`): `ClientLive.queued` and `.status` are kept as the protocol
      says, absent in a `live` frame meaning unchanged (`Conversation::apply`). Each waiting message is a card with
      its mode's stripe, quote cards, a two-line body that opens on a tap, and its files; ✕ and ✎ call
      `POST /api/queued/withdraw` on a thread and the answer comes back through the stream channel: `aborted` takes
      it out, anything else says the agent already has it, a failed call says it could not be taken back, both as a
      toast. ✎ then puts it back as web does: quotes as quotes, the draft already there kept above it, its mode and
      files restored, the caret in the field. An agent's message has no ✎. Stop and an Interrupt answer the
      messages they took out of the queue (`withdrawn`), and each comes back the way ✎ brings one back.
    - **Drafts** are per session and in memory, as web's `sdk/composer.ts` keeps them (`drafts.rs`): the field is
      the open session's, and `open` swaps the text of the session left for the one entered. A draft's
      undo history does not survive a switch.
    - **Input history** (`history.rs`): the newest 100 messages sent per session, never the same twice in a row,
      for the 50 sessions used last, in `history.json` beside the prefs; it is queued to the writer thread when a
      message is sent, as web writes `localStorage` then. ArrowUp and ArrowDown walk them from the first and last logical line of a collapsed caret
      (`on_key_preview`, since the field would take the keys), with web's rules: the draft comes back at the end,
      typing ends a walk, Up with nothing to show still holds the caret.
    - **Files** (`attachments.rs`, `ui/attachments.rs`): the attach button is the platform's picker
      (`Tx::open_files`), a paste of files or of a picture takes them from the clipboard
      (`on_input_paste`, `ClipboardContent`), and a drop anywhere on the window takes them
      (`on_drop_files` on the root, with a "Drop to attach" cue from `on_drop_hover`). Each file shows at once as a
      card and uploads on a thread of its own, `POST /api/files` with the bytes as the body and the name
      URI-encoded in `x-filename`; the answer comes back through the stream channel and lands in the session that
      asked, open or not. A card is uploading (a spinner), done (a thumbnail through `images.rs` for a picture, its
      size otherwise, a press opens the viewer), or failed (the error's border and words); each has a button to
      take it out. Send waits for uploads, and the paths of the ones that are up go in `files`.
    - **Completion** (`completion.rs`, `fuzzy.rs`): a draft that is only `/name` offers the commands (`/new`,
      `/model`, `/compact`) and the session's skills (`GET /api/skills`), the closest name first; an `@` that
      starts a word before the caret offers the folder's files (`GET /api/project-files`, shortest first with
      nothing typed, else by `fuzzy_score` and then length, 30 at most). `fuzzy.rs` is `lib/fuzzy.ts` and its
      scores are read off it; offsets are in characters where web's are UTF-16 units. The list is `rune-kit`'s
      `PopupList` in its default look (a row is its name with the words after it as the item's description), anchored above
      the box (web hand-builds a `cmdk` popup): the arrows move the mark round, Tab or
      Enter pick, Escape closes it until the text changes, all from the field's `on_key_preview`, so the field
      does not eat them. A pick of `/new` or `/model` runs it (unless a file or a quote waits, when it is only
      filled in as text); a pick replaces the mention and is one undo step. The lists are fetched off the UI
      thread when a session opens, as web does when its composer mounts, and an answer for another session is
      dropped.
    - **Commands** (`commands.rs`): a message that is only `/new`, `/model` or `/compact [instructions]`, with no
      quotes or files, is run instead of sent, and is not remembered in the history. `/new` starts a session in
      the open one's folder (`POST /api/sessions`) and opens it; `/model` opens the picker; `/compact` is
      `POST /api/commands`, answered with a warning toast when there was nothing to do (`empty`) or the server's
      own sentence when it refused (a 400's `error`).
    - **Model chip and picker** (`model_chip.rs`, `model_menu.rs`, `model_dialog.rs`): the chip shows the model's
      short name and its thinking level in the level's colour (`Theme::thinking`); it and `/model` open the
      picker once `GET /api/models` has answered, as web's does. The picker is `rune-kit`'s `Dialog` (`ui/dialog.rs`: full
      screen on a phone, a 576 pt card from `sm` up) with `SegmentedControl` tabs for scoped and all (web's
      `Tabs`) as a header action beside the close button, a kit `TextInput` search, the models in a `virtual_rows` list (a name, its provider, its window and a
      default/current mark; `+` and `−` move a model in or out of the scoped list on the all tab), the model's
      thinking levels, Make default and OK. The mark moves with the arrows, Home and End, Enter or a double
      press applies, and OK applies the marked model at the level shown (the first it has when it lacks the
      session's). Applying is `POST /api/agent`, then `GET /api/sessions`, as web's `reload`; scoped and default
      changes read the lists again. What the dialog is doing is one enum, `Picker` (`Closed`, `Loading`,
      `Open`), advanced by `step`.
    - **Status line** (`meta.rs`): the `composer` slot's fields under the box, drawn as data (label, a meter that
      turns warn or danger, text, the title as help) without knowing which extension sent them.
    - A send that was refused keeps the draft, the quotes and the files, and says why; one the server took
      clears what it carried, not what was added meanwhile. Messages are remembered when they are sent (web does
      the same), not when they are taken.
- **Two server addresses**, the same server reached from two places. Each is the environment's at
  start (`PI_DURABLE_LOCAL_URL`, `PI_DURABLE_REMOTE_URL`), else the prefs file's (`local_url`,
  `remote_url`), so a stale file never beats a deliberate override, else the one built in (`option_env!` of the
  same names), else `http://127.0.0.1:8788` and no remote. An iPhone app has no environment, so `build.sh iphone` builds
  them in: local is `https://<this Mac's en0 address>:5192`, the HTTPS `pnpm preview:phone` of
  `docs/running.md`, which proxies `/api` to the server; remote is `$PI_DURABLE_REMOTE_URL`, such as
  Tailscale Serve's `https://<machine>.<tailnet>.ts.net:8443`. Rebuild when the Mac's address changes.
  Settings edits both. The app asks `GET /api/health` of local, then remote, 2 s each, and uses the first that answers, so
  local wins when both do. It asks again only when a stream fails to open (`api::follow`, inside the
  reconnect backoff, never per frame), so a stream moves to the other server when the one in use goes
  away, and, from the remote one, back to local once it answers again (below). The sidebar's last line names the server in use.
- **A stream on the remote server goes back to the local one.** While a stream is open on the remote server, a thread
  of its own asks the local one's `GET /api/health` every 60 s (`api::back_to_local`, parked on a channel meanwhile,
  so it never spins and never touches the UI thread); once local answers it is picked, and the stream, which cannot
  be closed from outside, ends at the server's next frame or heartbeat (`sse::read` tells the reader of a
  heartbeat as an empty event, at most 45 s) and opens again on local without a failure message or a back-off. Each
  of the two streams does this once per connection to the remote server, and a stream whose sibling has already
  picked local follows at its own next check. Tested with stub servers: it stays while local is down and moves once when it
  comes up.
- **Debug builds optimise their dependencies** (`[profile.dev.package."*"] opt-level = 2`): a session switch is
  text shaping and layout inside Rune, which an unoptimised build runs 10-50x slower (a switch took 120 ms at the
  median, 720 at the worst, and 9 and 41 now). A clean build goes from about 50 s to about 2 min, once; this crate's
  own rebuilds are as fast as before. They carry no debug info (`debug = false`): it made a clean macOS debug build
  5.2 GB instead of 1.9 GB, and Cargo keeps a copy per platform and per Rune revision until `./build.sh clean`.
- **Prefs are Rune's `prefs` store** (`src/prefs.rs`), not a serde struct of our own: it already puts
  `prefs.json` in `~/Library/Application Support/pi-durable-agent` on macOS, the app sandbox's
  `Library/Application Support` on iOS and `%APPDATA%\pi-durable-agent` on Windows, writes it
  atomically, and starts empty (keeping `prefs.json.bad`) when the file is corrupt. `RUNE_PREFS_DIR`
  moves the folder. The keys are `flavour`, `last_session` (reopened once the first list shows it
  still exists, as web's `localStorage` `session`), `sidebar_width` and `sidebar_collapsed` (web's
  `sidebarWidth` and `sidebarCollapsed`), `width` and `diff_layout` (web's `width` and `diff-layout`), `local_url`
  and `remote_url` (an empty `remote_url` says there is none, where no key leaves the built-in one in force). What was sent to each session
  is not here but in `history.json` beside it (`composer/history.rs`: the 50 sessions used last, 100 messages
  each), so a send does not rewrite `prefs.json`. **Nothing writes on the UI thread**: Rune's `Prefs::set`
  reloads, parses and `fsync`s the file (5 ms warm, 16 ms cold), which Rune's own warning caught in `poll`
  when the last session was reopened (`poll blocked 16 ms (CPU 1 ms)`). `persist::Writer` owns the store on a
  thread, `set` only queues, writes to a key are applied in order and a burst of them is written once as its
  last value; reads are of the copy made as the app started. `App::on_close` flushes (and waits for the layout
  and favourites writers), so a quit does not lose the last write; on iOS that hook runs only when the app terminates (`WillTerminate`), so when it is put in
  the background a write is only as safe as its having started at once, which queuing it does. Tests use `Prefs::memory()`, never the real file.
- **The theme is Catppuccin, copied by hand** into `sdk/src/theme.rs` from `web/src/styles/`: the four
  flavours' palettes, the `--role-*` names mapped to the same palette entries, and the type sizes and
  spacing (`stripe`, `header`). Views name a role (`s.theme.panel`), never a colour: no colour literal
  exists outside that file, as in web. `flavour` in prefs picks one (default Mocha); Latte is light and
  the others dark, which is also what Rune's window chrome and `rune-kit`'s `MarkdownStyle` are told.
  Sans is `system-ui`, which Rune resolves to San Francisco on macOS; mono is JetBrains Mono, the
  `woff2` files from `web/src/fonts`, which Rune decodes once its `woff2` feature is on (it adds only
  `rune-brotli`, from the same checkout). Rune's own `tok::Theme` is not used: views paint with the roles
  directly, and `rune-kit`'s Markdown is restyled through `MarkdownStyle`'s builders and its code
  colours through `SyntaxTheme`, mapped as `web/src/lib/highlight.ts` maps them. The components of
  `rune-kit` that take a `Kit` get one per flavour from `Theme::kit`: derived from the canvas, ink and accent,
  then made square (the app's own surfaces are), with the panel role as the dialog's fill, the `sunken/70` scrim,
  the soft edge as the hairline of `SplitView`, `Menu` separators and scroll bars, the segmented groove and raised
  segment in `sunken` and `raised`, the kit's danger tones (Stop, invalid fields) from the `danger` role
  (the kit derives them from a neutral red otherwise), its text and icon tones from `ink`, `muted` and `faint`, a row
  under the pointer in half `raised`, pressed or chosen in `raised`, every menu, popover and popup list in the `panel` role with an `edge_soft`
  border and the accent for a chosen item's mark (web's `bg-panel border-edge-soft`, `data-[highlighted]:bg-raised`), the dialog title in
  `text-interface` medium. **Nothing else is set**: sizes, type, padding and row heights of `Dialog`, `Menu`,
  `PopupList`, `Button`, `IconButton`, `SegmentedControl` and `TextInput` are the
  kit's own, which is not web's pixels (web is no longer the reference for them). A row of thinking levels that cannot all be read in a phone's width scrolls (`as_tabs().fit()`). The keyboard focus ring is the accent
  (`PaletteFocus::Accent`), where Rune's default is the system's blue.
- **A failure to reach the server is said as web says it**, not as the system does: `api::plain` turns what ureq says
  (refused, reset, no route, a read that went silent, an address that is nowhere, a certificate that was not accepted)
  into "the server did not answer" (web's `issue`), "…in time", "the server's address was not found", "the server's
  certificate was not accepted" or "the server refused the request (503)", never `io: Connection refused (os error 61)`.
  The status bar says it as web's issue does, in lower case; the sidebar and the home page start it with a capital.
- **What is read out holds what is seen** (label in name): a session's row says its title and its age, a folder and a
  section their name and how many they hold, a menu item of the status menu its title, folder and age.
- **Cargo features** are each there for one thing: `rune`'s `native-file-dialog` is the desktop's open and save
  dialogs, which the attach button's `Tx::open_files` needs (without it a Mac says "file dialogs need Rune's
  native-file-dialog feature"; iOS has its own document picker); `woff2` decodes web's mono font;
  `rune-kit`'s `menu` is the send modes', the status bar's and the session list's `Menu`, `extra-widgets` the picker's
  `SegmentedControl`, `shell-layout` the sidebar's `SplitView`, and `markdown` and `syntax` the transcript's.
- **Web builds some components by hand only because a browser lacks them**: the route and history
  stack, visual-viewport pinning, the service worker, the shell rebuild (`/api/build`), hand-made
  dialogs, menus, sheets and toasts, and the clipboard and drop plumbing. Native does not port those;
  it uses Rune's own components and the platform's services (`Dialog`, `Menu` and `context_menu`,
  `Popover`, `Toast`, `Tx::open_file`, the clipboard, `on_drop_files`). Extensions' pages and panels
  stay an empty slot until the extensions' native halves exist.
- **HTTP is `ureq` on the OS's own TLS** (`native-tls-no-default`, `RootCerts::PlatformVerifier`):
  Security.framework on macOS and iOS, so mkcert's CA, once trusted on the phone, is trusted here
  too. Rune's `rune-http` has no TLS of its own, and its native connector covers macOS only.
- **JSON is `serde`**: `src/protocol.rs` mirrors only the fields of `shared/protocol.ts` the client
  shows; unknown fields are ignored, so the server can add some freely.
- **Blocking calls run on `rune::Latest`'s worker pool**, and `poll` takes the answer on the UI
  thread, as Rune's `examples/fetch` does.
- **On macOS the content runs under the titlebar**, so the header is the titlebar: it starts after
  `cx.titlebar_inset()` (the traffic lights) and drags the window.
- **Extensions' native halves are crates the app links** (`extensions/<name>/native/`, package
  `pi-durable-agent-<name>`, on `native/sdk/`). Rust links statically, so each half is a line in
  `Cargo.toml`'s dependencies; Cargo cannot take one from a folder scan, so `build.rs` stops the build with
  the missing line and writes `halves::<S>()`, which calls each half's `half::<S>()`: the core names no
  extension. A half is generic over the app's state (`S: Host`), as `rune-kit`'s components are, because
  Rune's handlers and the kit's (`Popover::on_close`) take `Fn(&mut S)` for the app's own `S`; `Host` gives it
  the theme (`native/sdk/src/theme.rs`, which the app uses too), the sessions, the server's actions
  (`api::action`, web's `callAction`), toasts, the draft and its own state in a `Store` keyed by type. The
  app's parts halves draw with live in the SDK too: `switch`, `alert`, `icon_button`, `text_button`,
  `progress` and `format`. A status item in the `header` slot sits at the end of the conversation's header (web's
  header items); a half's `page` takes the transcript's and the composer's place while it returns one, and its `ime`
  hears the input method for a caret it draws (`El::ime_cursor`), as `App::on_ime` hands it over. Its `key` hears every
  key first (`App::on_key_capture`), unless the focused element's key starts with `OWN_KEYS`, which it checks; its
  `commands` run by id through `Host::run_command`; `folder_items` sit on a folder's header in the session list (the
  list's memo takes their `version`), `folder_menu` items open a folder's menu, `session_row` marks sit between a
  row's title and its age (the memo takes their `version` too), a `session_filter`'s control sits before the archive
  switch with its menu at the window's root and narrows the list to the sessions it keeps, a `session_menu` item with a
  `submenu` opens it instead of running, and `home` sections follow the home page's groups. A half is drawn and its
  poll runs while `GET /api/extensions` (read at start and by Settings) lists its folder as on, so a switch
  in Settings hides it at once. A new or changed half needs a rebuild; there is no live reload.

## Platforms

One `src/main.rs` for all of them; what differs is the target of `build.sh` that bundles it.

- **macOS app** (`build.sh mac`): `cargo build --release`, then Rune's own bundler, from the checkout Cargo fetched for
  the pinned rev: `scripts/mac-app` is a wrapper of `scripts/mac_app_install.py`, which installs to `~/Applications`
  and launches the app, so the script calls that file's `build` (the Info.plist, the executable, the signature) for
  `target/mac/PiDurable.app` alone. Bundle id `dev.vantuh.pi-durable` (`BUNDLE_ID`), the two server addresses compiled
  in (`PI_DURABLE_LOCAL_URL`, default `http://127.0.0.1:8788`, and `PI_DURABLE_REMOTE_URL` if set), since a Dock launch
  has no environment. **Signed with the Apple Development identity in the keychain** (found with `security
  find-identity`, `MAC_APP_SIGN` overrides, `-` is ad hoc), else ad hoc; `codesign --verify --strict` runs on the
  result. Neither can be notarized, and `spctl` says "rejected" for both, but Gatekeeper only judges a quarantined
  file, and a bundle built and copied on this Mac is not one (it launches, checked with `open`); a copy sent to
  another Mac would be blocked. The identity is the one worth having: the signature is the same from build to build,
  where an ad-hoc one changes with each binary, and macOS keeps asking again about what it was allowed to do.
  `--install` quits a running copy, replaces `/Applications/PiDurable.app` and leaves opening to you.
  A release binary is 59 MiB (no `strip`, no LTO; `strip -x` would make it 48 MiB), the bundle 58 MiB.
- **iPhone** (`build.sh iphone`): always a release build (51 MiB binary, 52 MiB bundle, against a debug binary of 82 MiB
  and a bundle of 211 MiB); a debug one is slower and misreports how the app runs. `--no-install` stops after the
  bundle, for a machine without the iPhone.
- **Bundle ids**: `build.sh iphone` and `ipad` default to `dev.vantuh` (the one its provisioning profile is for), `sim`
  and `mac` to `dev.vantuh.pi-durable`, so the simulator's container path and prefs differ from the iPhone's.
- **iPad** (`build.sh sim`, then `build.sh ipad` for a real one: an iPhone app bundle from `ios-app` has
  `UIDeviceFamily` 1 and 2 and lists all four orientations, with no `UIRequiresFullScreen`, so an iPad runs it
  full-screen, rotated, in Split View and in Slide Over). Checked in the iOS 27.2 simulator, iPad Pro 13-inch (M5),
  reading the live server at `http://127.0.0.1:8788` (the simulator shares the Mac's network; the HTTPS LAN address
  would need mkcert's CA installed in it): the home page and an open session at 1032 × 1376 pt, portrait. The layout is
  by width and web's `lg`: 1032 pt is above 1024, so the sidebar sits beside the conversation, with the status bar and
  the composer inside the safe area (`cx.safe_area()` pads the root; the strip under the status bar is the home
  indicator's). The widths of landscape (1376), Split View (678, 438) and Slide Over (320) were drawn headless with
  `--snap --size`: the sidebar beside the conversation at 1376, the conversation alone with the Sessions sheet from 678
  down. At 320 the model chip's name gives way to its level (by design, `shrink`), as on a narrow phone.
  **Not tried, because this Xcode (27) has no Simulator app and `simctl` can neither rotate nor tap nor press a key**:
  the real landscape and Split View (nothing here resizes a window), the software keyboard above the composer
  (`composer/tests.rs` covers `keyboard_inset`, a phone's keyboard is the one that was run), the hardware keyboard and
  the pointer's hover (`hover_fill` is Rune's, not state). Try them on an iPad before trusting them. Opening a session
  in the simulator is a prefs file written into its container: `{"last_session": <id>}` in
  `Library/Application Support/pi-durable-agent/prefs.json` (`xcrun simctl get_app_container booted dev.vantuh.pi-durable
  data`).
- **Windows**: not built. The plan is a cross-build from this Mac with `cargo-xwin` (`cargo xwin build --release
  --target x86_64-pc-windows-msvc`, which fetches the MSVC headers and libraries), after reading Rune's own Windows
  notes for the features its GPU backend needs. `ureq`'s `native-tls` is SChannel there. Nothing of it is tried, and
  the prefs folder (`%APPDATA%\pi-durable-agent`) and the file dialogs are as Rune documents, unchecked.

## iPhone setup, once per machine

1. Xcode → Settings → Accounts: add an Apple ID. A free one works.
2. Create any iOS App project whose bundle id is `dev.vantuh` (the new-project dialog builds it
   from Organization Identifier and Product Name; Signing & Capabilities lets you edit it later),
   pick the personal team, and press Run with the iPhone as the destination.
3. On the iPhone: Settings → General → VPN & Device Management → the developer certificate → Trust.
   Until then the install succeeds and the launch fails with `Unable to launch dev.vantuh because
   it has an invalid code signature, inadequate entitlements or its profile has not been explicitly
   trusted by the user`.
4. The iPhone needs Developer Mode on and must be paired (trusted) with this Mac, once, over the cable.

After that the cable is not needed: `devicectl` reaches a paired device over the local network while it is awake and
on the same Wi-Fi as this Mac (a network that isolates its clients blocks it). `build.sh` picks the first paired
device of the kind asked whose `xcrun devicectl list devices` state is not `unavailable`; a locked one installs but
does not launch (`the device was not, or could not be, unlocked`). An iPad follows the same steps; the profile covers
every device Xcode has registered for the team.

A free team's profile lasts 7 days. When it expires, `build.sh` stops with
`no unexpired profile for dev.vantuh`: press Run in that Xcode project again. `BUNDLE_ID` and
`DEVICE` (a UDID or name from `xcrun devicectl list devices`) override the defaults.

## Where native still differs from web, and why

Web is no longer the pixel reference: where `rune-kit` has a component, its default look is used (see the theme above),
and the colours are the Catppuccin roles. What follows is what a component does not allow, or what is hand-built on
purpose:

- **Kept by hand, on purpose**: the extension switch (`sdk/src/switch.rs`, web's square 36 by 20 with a 16-point thumb on `rune-kit`'s headless `Switch`; the user prefers it to the kit's capsule), the Appearance flavour cards (see Settings), the settings sheet and the session list's sheet (`modal` over a panel; `drawer.rs` takes `rune-kit`'s
  headless `DrawerState` for the swipe, not its `Drawer`, which wraps the body in a scroll the list cannot live in), the model
  list and the folder picker's two lists (rows with a double press, a scope button and their own arrow keys from the
  search field; `PopupList` is a popup that takes the keys itself), the code block's copy button (`CopyButton` wants one
  `CopyButtonState` per button, where one `State::copied` serves every block), the toast's surface (`composer/notice.rs`, web's `sonner.tsx` look on `rune-kit`'s headless `Toast`: square, the
  panel role, an edge border, meta type; the user asked for it, and the kit's `Toast` hard-codes its radius and
  fill), and toasts' places (web's, kept because a
  session's toast at the top right is behaviour).

- **Inline code** is `rune-kit`'s chip: 4 points rounded, about 18 tall, no border, its padding made of spaces that cannot
  wrap (`inline_code_pad(4)`), where web's is square, 21.5 tall with a soft border. The kit has no setting for the radius, a
  border or a vertical padding, and what `Markdown::render` returns is one memo placeholder, so there is no tree to walk and
  put a `SpanBox` (which has all of them) on. A chip that wraps at one of its own spaces paints that space past the end of
  the line, as a hanging space is, about 8 points into the transcript's margin on a phone; the kit has no setting for it.
- **A table** keeps the kit's 16 points under it where web has 12 (`table_margin` has no setter), and a chip in a cell is
  counted by the kit without its padding, so a column can be a few points narrow.
- **A diff** has a gutter for each side, old and new, where web's has one number (`DiffView` has no single-gutter option).
- **A menu item** is the kit's: its size, padding and font are its own, and the send modes mark the chosen one with the
  kit's dot (`radio`, which a screen reader hears as a radio item, as web's `DropdownMenuRadioItem`), where web draws a check.

## Not built yet

Each of these is a step toward the web client's screen, and each proves one thing before the next
depends on it:

- the transcript: an agent's message (`author`), extensions' tool views and icons, the user message's
  hover timestamp, find in an answer, a message's `@path` as a badge with its icon in the flow of the
  words (here it is tinted text);
- the composer: the usage figures of web's status line, a file's own picture while it uploads (a picture
  shows once the server has it), the "Attaching…" card after a drop, a hit area around Send for a fingertip,
  the thinking levels coloured when they are not the selected one, and extensions' own items in the composer's
  row (they wait for the extensions' native halves);
- the shell and the session list: dragging a folder to a section or to a new place (web's dnd-kit; here the folder's
  menu moves it, which web's has too), the fold and the page opening with motion, the shortcuts of web's commands but `sidebar.focus` (`sidebar.toggle`, `session.search`,
  `session.new`, `session.prev`, `session.next`, `session.rename`), the working-state mark's motion (the mark is
  web's reduced-motion look), the favicon on the collapsed rail (it is on Home), extensions' status items, header items and home groups, the
  folder picker's options from extensions (a worktree's "new branch"), and a toast stack (one shows at a time);
- platforms: a Windows cross-build, and on an iPad what `Platforms` says was not tried (rotation, Split View, the keyboard,
  the pointer); the macOS app is not notarized, a launch screen and a version number that moves are not made.

Left for later, on purpose:

- **Settings left out**: web's Rebuild button (it builds web's `dist/`), the extensions' details pages and their
  own sections of the sheet (React components). The sheet and its dialogs above a phone's keyboard are not tried on a
  device.
- **What the extensions' native halves can reach** grows with the halves: `Host` and `native/sdk/` hold what
  the ported ones need and nothing more. A slot web has and the SDK does not (panels, the session row's
  items) is added by the first half that needs it.
- **Protocol types.** `shared/protocol.ts` is mirrored by hand in Rust as the client needs each
  type; generate them only when the copies start to drift.
