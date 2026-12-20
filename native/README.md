# native

A second client of the server's HTTP API, beside `web/`, written in Rust on
[Rune](https://github.com/anomalyco/rune): one GPU-rendered UI from the same code on macOS and on
an iPhone. It is a prototype: today it opens one window with the project's name and nothing else.
The server is unchanged; this folder only ever talks to it over HTTP and SSE.

## Running it

```bash
cd native
cargo run                               # a window on this Mac
cargo run -- --snap target/window.png   # render it headless to a PNG (debug builds)
./ios-device.sh                         # build, sign, install and launch on the connected iPhone
./ios-device.sh --release
```

The first build takes about 40 s; `ios-device.sh` after that about 10 s.

## What has been checked

- The same `src/main.rs`, with no platform code, builds and runs on macOS (arm64) and on an
  iPhone 15 Pro Max (iPhone16,2), installed from this Mac over the cable.
- `--snap` renders the window headless; Rune's `--tree`, `--script` and `--scene` work the same way
  and are how an agent checks a screen without opening it.
- `cargo fmt --check` and `cargo clippy -- -D warnings` pass. `pnpm check` and `pnpm test` do not
  look at this folder.

Not checked yet: the iOS Simulator, a `--release` iPhone build, Android.

## Decisions

- **Rune, pinned to one `dev` revision** in `Cargo.toml`. Rune is pre-release, its API moves fast,
  and it takes no pull requests. Bump the rev on purpose, and read its `CHANGELOG.md` when you do.
- **Rust 1.99.1**, in `rust-toolchain.toml`, because Rune's own toolchain file pins it. Cargo 1.98
  cannot read Rune's manifests: `` `default-features = false` cannot override workspace's
  `default-features` `` surfaces as `no matching package named 'rune' found`. Bump the channel
  together with the Rune rev. The file also lists `aarch64-apple-ios`, so rustup installs that
  target by itself.
- **iPhone builds go through Rune's `scripts/ios-app`**, taken from the checkout Cargo already
  fetched (`cargo metadata`), not from a clone. `ios-app` looks for the binary in Rune's own
  `target/`, so `ios-device.sh` builds with Cargo first and passes the binary with `--binary`.
- **Signing borrows Xcode's team profile.** There is no Xcode project for this app. Xcode makes a
  provisioning profile only for a project it runs, so a throwaway iOS App project with the same
  bundle id (`dev.vantuh`, the default `BUNDLE_ID`) is run on the iPhone once; `ios-device.sh` then
  takes the newest unexpired profile for that id from
  `~/Library/Developer/Xcode/UserData/Provisioning Profiles`, signs with the certificate the profile
  names (by SHA-1), and uses the profile's entitlements minus the wildcard `keychain-access-groups`.
- **The UI is one `view(&State)`** for every screen size: phone, tablet and desktop differ by width,
  not by code path.

## iPhone setup, once per machine

1. Xcode → Settings → Accounts: add an Apple ID. A free one works.
2. Create any iOS App project whose bundle id is `dev.vantuh` (the new-project dialog builds it
   from Organization Identifier and Product Name; Signing & Capabilities lets you edit it later),
   pick the personal team, and press Run with the iPhone as the destination.
3. On the iPhone: Settings → General → VPN & Device Management → the developer certificate → Trust.
   Until then the install succeeds and the launch fails with `Unable to launch dev.vantuh because
   it has an invalid code signature, inadequate entitlements or its profile has not been explicitly
   trusted by the user`.
4. The iPhone needs Developer Mode on and must be paired (trusted) with this Mac.

A free team's profile lasts 7 days. When it expires, `ios-device.sh` stops with
`no unexpired profile for dev.vantuh`: press Run in that Xcode project again. `BUNDLE_ID` and
`DEVICE` (a UDID from `xcrun devicectl list devices`) override the defaults.

## Not built yet

Agreed order, each step proving one thing before the next depends on it:

1. The session list: `GET /api/sessions` once, on a background task. The server address is a
   setting, since on the iPhone the server is the Mac's address on the local network, not
   `127.0.0.1`.
2. The live list: the SSE stream `/api/sessions/events`, with a small SSE parser and reconnects.
   iOS drops the connection in the background, so the client reconnects when it comes back.
3. A read-only transcript: `GET /api/events` for one session, drawn with `rune-kit`'s streaming
   Markdown.
4. The composer: `POST /api/messages` and `POST /api/abort`.

Left for later, on purpose:

- **Extensions' native halves** (`extensions/<name>/native/`, in Rust). The React `web.tsx` halves
  cannot run here. When the first one is needed: `test/extension-layout.test.ts`,
  `docs/extensions.md` and `AGENTS.md` must allow the folder; Rust links statically, so the app's
  dependency list is generated from the folders and each crate registers itself (Rune's
  `rune-register`), keeping the rule that the core names no extension; and a new native extension
  needs a rebuild, not a live reload.
- **Protocol types.** `shared/protocol.ts` is mirrored by hand in Rust as the client needs each
  type; generate them only when the copies start to drift.
- **The Catppuccin theme**, mapped onto Rune's `Theme` once there is a screen to paint.
