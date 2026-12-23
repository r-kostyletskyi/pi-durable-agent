---
name: rune
description: How to write the native client in native/ on Rune (Rust GPU UI) without fighting the framework. Use before writing or reviewing any code in native/, porting a web/ screen to Rust, or looking up a Rune or rune-kit API.
---

# Rune in native/

`native/` is a Rust client of this repo's server, built on Rune (github.com/anomalyco/rune), a
pre-release framework pinned to one `dev` rev in `native/Cargo.toml`. Its API moves fast and your
training data is likely stale: look every API up in the pinned checkout, never guess.

## Find the pinned checkout

```bash
cd native && cargo metadata --format-version 1 \
  | jq -r '.packages[] | select(.name=="rune") | .manifest_path'
# → ~/.cargo/git/checkouts/rune-<hash>/<rev>/crates/rune/Cargo.toml; RUNE=<that>/../..
```

## Read before writing code

| File in `$RUNE`                                     | Why                                                                                  |
| --------------------------------------------------- | ------------------------------------------------------------------------------------ |
| `REACT.md`                                          | We port a React app. Concept map and "React habits that bite": read it whole.        |
| `examples/react-port/`                              | The same screens in React and Rune side by side, with headless tests.                |
| `examples/fetch/`                                   | Background work: `Latest<T>`, waker, `poll`.                                         |
| `docs/api-index.md`                                 | Every public `El`/`Cx`/`Tx`/`App`/`AppSpec` method. `rg <name>` before using one.    |
| `docs/kit-api-index.md`                             | Every public `rune-kit` item: check for a ready component before building one.       |
| `crates/rune/README.md`                             | Core model, layout rules, key routing, "Launching fast", "Agent tooling".            |
| `crates/rune-kit/README.md`                         | Components and theming (`Kit`, `MarkdownStyle`, `SyntaxTheme`).                      |
| `AGENTS.md` → "State", "Performance"                | Rules Rune holds its own examples to; they apply to this app too.                    |

`docs/rust-best-practices.md` and the rest of Rune's `AGENTS.md` (memory, pixel stability, GPU
backends) are for Rune's own internals: do not apply their micro-optimisations to app code.

## Rules

**State and data flow**

- One state `S`, one pure `view(&S, &mut Cx<S>) -> El`; handlers mutate `&mut S`. No component
  state, no lifecycle.
- Anything with modes or phases (a request and its retries, paging, scroll-follow, a drag, a menu
  that opens and closes) is one `enum` whose variants carry only their valid data, advanced by one
  `step` function (`rune::machine`). No clusters of `bool`/`Option`/timestamps encoding a mode.
- Network and disk run off the UI thread: `Latest<T>` for latest-wins requests, a thread plus
  channel plus `Waker` for streams (as `api::follow` does). Start them from `on_ready`, never in
  `view`.
- `poll` returns `true` only when visible state changed. A late answer to a superseded request
  changes nothing (`Latest`, `Attempt`, or a request id).
- No file I/O in `view`, `poll` or a frame: prefs writes stay tiny and rare.

**Views**

- Every repeated sibling has a stable `.key(..)` built from a server id, never a list index. Scope
  keys that repeat across panels (`"entry-42/copy"`). Tests run with `RUNE_STRICT_KEYS=1`.
- `memo(id, version, ..)`: the version covers every input the subtree reads, and handlers inside
  capture ids, not indices. Tests run with `RUNE_VERIFY_MEMO=1`.
- Long lists use `virtual_rows` with the row built inside its closure.
- Hover and press paint with `.hover_fill`/`.press_fill`/`.hover(..)`, never with state in `S`.
- A subtree that must keep its scroll, focus or field state while invisible uses `.hidden(true)`,
  not conditional omission.
- Read sizes with `cx.layout_size` or `cx.window_layout_with`, not `cx.window_layout`.
- Layout is Taffy, not CSS: everything is `flex-shrink: 0`; a scrolling `.grow(1.0)` column needs a
  bounded ancestor and `.min_h(0.0)` on every column between; text wraps only with `.wrap()`;
  borders draw inside the box.
- Ported web buttons need `.press_on_return()`; shortcuts that must win over a focused text field
  go in `.on_key_preview`.
- Prefer a `rune-kit` component (Menu, context_menu, Popover, Dialog, Tooltip, Toast, Collapsible,
  diff, Markdown) or a platform service (`Tx::open_file`, clipboard, `on_drop_files`) over a hand
  build. Web hand-builds some of these only because a browser lacks them; do not port those.

**This project**

- Colours, sizes and spacing come only from `native/sdk/src/theme.rs` (web's Catppuccin roles and
  tokens). No colour literal anywhere else. A missing role is copied from
  `web/src/styles/styles.css` into `theme.rs` first.
- Each screen follows its web counterpart: read the web component and use the same role, size and
  spacing. Keep `native/` file names close to web's (`transcript/`, `composer/`, `shell/`).
- Protocol types in `native/src/protocol.rs` mirror `shared/protocol.ts` only as far as the client
  reads them; unknown fields are ignored.
- Tests never reach a real server or the real prefs file (`Prefs::memory()`, port 9 for refused).

## Check your work

```bash
cd native
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings
RUNE_STRICT_KEYS=1 RUNE_VERIFY_MEMO=1 cargo test --workspace
cargo build --target aarch64-apple-ios
cargo run -- --snap target/x.png --scene sample --size 1100x720   # also 390x844, --scene latte
cargo run -- --tree target/x.json --scene sample                    # element tree, a11y
```

Read every PNG you render and compare it with web drawing the same state. Headless scripts
(`--script steps.json`, see `crates/rune/README.md` "Headless input scripts") can click and type
to reach a state a scene does not show.
