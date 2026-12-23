#!/usr/bin/env bash
# Builds the native client for one platform. Usage: native/build.sh <target> [options]
#
#   iphone, ipad  release build, signed, installed and launched on a paired device, over Wi-Fi or the cable
#                 [--no-install: build, bundle and sign only, no device needed]
#   sim           build for the booted iOS Simulator, install and launch [--release]
#   mac           release build, bundled as target/mac/PiDurable.app [--install: copy to /Applications]
#   windows       Windows x64 cross-build, served on the LAN at :8790 until its page's Stop
#                 [--once: stop after the first full download]
#   clean         delete the debug builds of every platform, keep release ones and the bundles
#                 [--all: `cargo clean`, everything in target/]; a build does the first past 20 GB
#
# Overrides: BUNDLE_ID, DEVICE (a UDID or name from `xcrun devicectl list devices`), MAC_APP_SIGN,
# PI_DURABLE_LOCAL_URL, PI_DURABLE_REMOTE_URL, PORT. Setup and the reasons: native/README.md.
set -euo pipefail
cd "$(dirname "$0")"

TARGET="${1:-}"
[[ $# -gt 0 ]] && shift
PROFILE=debug INSTALL=1 ONCE=0 ALL=0
[[ $TARGET == mac ]] && INSTALL=0
# Devices get release builds only: a debug one is slower and misreports how the app runs.
[[ $TARGET == iphone || $TARGET == ipad ]] && PROFILE=release
die() { echo "build $TARGET: $*" >&2; exit 1; }
for arg in "$@"; do
    case "$TARGET:$arg" in
        sim:--release) PROFILE=release ;;
        iphone:--no-install | ipad:--no-install) INSTALL=0 ;;
        mac:--install) INSTALL=1 ;;
        windows:--once) ONCE=1 ;;
        clean:--all) ALL=1 ;;
        *) die "unknown option $arg" ;;
    esac
done
release_flag() { [[ $PROFILE == release ]] && echo --release || true; }

# Rune's own scripts, from the checkout Cargo already fetched for the pinned rev.
rune_dir() {
    cargo metadata --format-version 1 | node -e '
        const meta = JSON.parse(require("node:fs").readFileSync(0, "utf8"));
        const rune = meta.packages.find((p) => p.name === "rune");
        process.stdout.write(require("node:path").resolve(rune.manifest_path, "../../.."));
    '
}

# The app icon is web's home-screen one, as an asset catalog, as Xcode builds it. 180 px is the iPhone's own size,
# so the 1024 px copy actool asks for loses nothing there.
ios_icons() {
    icons=target/ios/AppIcon.xcassets
    mkdir -p "$icons/AppIcon.appiconset"
    sips -z 1024 1024 ../web/public/icons/apple-touch-icon.png --out "$icons/AppIcon.appiconset/icon.png" >/dev/null
    echo '{"images":[{"filename":"icon.png","idiom":"universal","platform":"ios","size":"1024x1024"}],"info":{"author":"xcode","version":1}}' \
        >"$icons/AppIcon.appiconset/Contents.json"
}

# Rune's bundler writes only a top-level CFBundleIconName, which iOS ignores: the icon shows with actool's
# CFBundleIcons, so they go in here and the caller signs the bundle again.
ios_plist() {
    local plist="$1/Info.plist"
    plutil -replace CFBundleIcons -json '{"CFBundlePrimaryIcon":{"CFBundleIconFiles":["AppIcon60x60"],"CFBundleIconName":"AppIcon"}}' "$plist"
    plutil -replace 'CFBundleIcons~ipad' -json '{"CFBundlePrimaryIcon":{"CFBundleIconFiles":["AppIcon60x60","AppIcon76x76"],"CFBundleIconName":"AppIcon"}}' "$plist"
    # Dictation's microphone: without the key iOS ends the app at the first recording.
    plutil -replace NSMicrophoneUsageDescription -string "Dictation records your voice and sends it to your Pi Durable server to transcribe." "$plist"
}

# Needs once: an Apple ID in Xcode (Settings → Accounts), and any Xcode iOS project with bundle id $BUNDLE_ID run on
# the device, so Xcode writes the profile. A free team's profile lasts 7 days: when it expires, press Run in that
# project again.
device() {
    local kind="$1"
    BUNDLE_ID="${BUNDLE_ID:-dev.vantuh}"

    # The newest unexpired profile Xcode made for this bundle id.
    local profile="" best="" now plist app_id expires
    now="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
    for f in "$HOME/Library/Developer/Xcode/UserData/Provisioning Profiles"/*.mobileprovision; do
        [[ -e "$f" ]] || continue
        plist="$(security cms -D -i "$f" 2>/dev/null)" || continue
        app_id="$(plutil -extract Entitlements.application-identifier raw -o - - <<<"$plist")"
        expires="$(plutil -extract ExpirationDate raw -o - - <<<"$plist")"
        if [[ "$app_id" == *".$BUNDLE_ID" && "$expires" > "$now" && "$expires" > "$best" ]]; then
            profile="$f" best="$expires"
        fi
    done
    [[ -n "$profile" ]] || die "no unexpired profile for $BUNDLE_ID: run an Xcode project with that bundle id on the device once"

    local work="target/ios/sign"
    mkdir -p "$work"
    security cms -D -i "$profile" >"$work/profile.plist"
    # The app gets the profile's entitlements, less the wildcard keychain group Xcode never signs with.
    plutil -extract Entitlements xml1 -o "$work/entitlements.plist" "$work/profile.plist"
    plutil -remove keychain-access-groups "$work/entitlements.plist" 2>/dev/null || true
    # Sign with the certificate the profile names, by its SHA-1, so the right identity is used.
    local identity
    identity="$(plutil -extract DeveloperCertificates.0 raw -o - "$work/profile.plist" | base64 -d | shasum -a 1 | cut -d' ' -f1 | tr a-f A-F)"
    security find-identity -v -p codesigning | grep -q "$identity" || die "the profile's certificate is not in the keychain"

    # A paired device is reached over the local network as well as the cable; "unavailable" means neither answers.
    if [[ $INSTALL == 1 && -z "${DEVICE:-}" ]]; then
        xcrun devicectl list devices --json-output "$work/devices.json" >/dev/null
        DEVICE="$(node -e '
            const { result } = JSON.parse(require("node:fs").readFileSync(process.argv[1], "utf8"));
            const device = result.devices.find((d) => d.hardwareProperties.deviceType === process.argv[2] && d.hardwareProperties.reality === "physical" && d.connectionProperties.pairingState === "paired" && d.connectionProperties.tunnelState !== "unavailable");
            process.stdout.write(device?.hardwareProperties.udid ?? "");
        ' "$work/devices.json" "$kind")"
        [[ -n "$DEVICE" ]] || die "no paired $kind in reach: unlock it on this Mac's Wi-Fi, or connect the cable"
    fi

    # The app is built with its two server addresses in it (an iPhone app has no environment). Local is
    # `pnpm preview:phone` on this Mac's LAN address, HTTPS once mkcert's certificate is set up; remote is
    # $PI_DURABLE_REMOTE_URL when set, such as Tailscale Serve's `https://<machine>.<tailnet>.ts.net:8443`
    # (docs/running.md). The app uses the first that answers, local first.
    export PI_DURABLE_LOCAL_URL="${PI_DURABLE_LOCAL_URL:-https://$(ipconfig getifaddr en0):5192}"
    echo "build $TARGET: local  $PI_DURABLE_LOCAL_URL"
    echo "build $TARGET: remote ${PI_DURABLE_REMOTE_URL:-(none)}"
    cargo build --target aarch64-apple-ios $(release_flag)

    # `ios-app` looks for the binary in Rune's own `target/`, so it is passed with `--binary`.
    local rune app="target/ios/device/$PROFILE"
    rune="$(rune_dir)"
    ios_icons
    "$rune/scripts/ios-app" -p pi-durable-agent-native --target device \
        --binary "target/aarch64-apple-ios/$PROFILE/pi-durable-agent-native" \
        --icon "$icons" --name PiDurable --bundle-id "$BUNDLE_ID" --out "$app" \
        --sign "$identity" --provisioning-profile "$profile" --entitlements "$work/entitlements.plist"
    ios_plist "$app/PiDurable.app"
    codesign --force --sign "$identity" --entitlements "$work/entitlements.plist" "$app/PiDurable.app"

    [[ $INSTALL == 1 ]] || { echo "build $TARGET: built $app/PiDurable.app"; return; }
    xcrun devicectl device install app --device "$DEVICE" "$app/PiDurable.app"
    xcrun devicectl device process launch --device "$DEVICE" --terminate-existing "$BUNDLE_ID"
}

# Boot one first: `xcrun simctl list devices available | grep -i ipad`, then `xcrun simctl boot <UDID>`. The
# simulator shares this Mac's network, so the app reads http://127.0.0.1:8788 (`pnpm dev`); the LAN's HTTPS
# address would need mkcert's CA installed in the simulator. The default bundle id is dev.vantuh.pi-durable, not the
# device's dev.vantuh. Screenshots: `xcrun simctl io booted screenshot target/ipad.png`.
sim() {
    BUNDLE_ID="${BUNDLE_ID:-dev.vantuh.pi-durable}"
    export PI_DURABLE_LOCAL_URL="${PI_DURABLE_LOCAL_URL:-http://127.0.0.1:8788}"
    cargo build --target aarch64-apple-ios-sim $(release_flag)

    # Rune's bundler signs ad hoc, which the simulator accepts; simctl installs and launches it on the booted device.
    local rune app="target/ios/sim/$PROFILE/PiDurable.app"
    rune="$(rune_dir)"
    ios_icons
    "$rune/scripts/ios-app" -p pi-durable-agent-native --target sim \
        --binary "target/aarch64-apple-ios-sim/$PROFILE/pi-durable-agent-native" \
        --icon "$icons" --name PiDurable --bundle-id "$BUNDLE_ID" --out "target/ios/sim/$PROFILE"
    ios_plist "$app"
    codesign --force --sign - --timestamp=none "$app"
    xcrun simctl install booted "$app"
    xcrun simctl launch booted "$BUNDLE_ID"
}

# Signing: the Apple Development identity in the keychain when there is one, else ad hoc (MAC_APP_SIGN overrides, `-`
# is ad hoc). Neither can be notarized, which a bundle built and installed on this Mac does not need (nothing
# quarantines it); the identity keeps the signature the same from build to build, which an ad-hoc one does not.
mac() {
    BUNDLE_ID="${BUNDLE_ID:-dev.vantuh.pi-durable}"
    # The addresses are compiled in (`option_env!` in src/api.rs): a Dock launch has no environment.
    export PI_DURABLE_LOCAL_URL="${PI_DURABLE_LOCAL_URL:-http://127.0.0.1:8788}"
    echo "build mac: local  $PI_DURABLE_LOCAL_URL"
    echo "build mac: remote ${PI_DURABLE_REMOTE_URL:-(none)}"
    cargo build --release

    # Rune's `scripts/mac-app` installs to ~/Applications and launches the app, so its `build` (the same function) is
    # called for the bundle alone.
    local rune app=target/mac/PiDurable.app
    rune="$(rune_dir)"
    # By SHA-1, as the device build does, so two certificates with one name cannot make codesign ambiguous.
    export MAC_APP_SIGN="${MAC_APP_SIGN:-$(security find-identity -v -p codesigning | awk '/"Apple Development:/ {print $2; exit}')}"
    rm -rf "$app"
    mkdir -p target/mac
    # The app icon is web's, ../web/public/icons/icon-512.png; no 512@2x, which would only upscale it.
    local iconset=target/mac/icon.iconset
    rm -rf "$iconset"
    mkdir -p "$iconset"
    for size in 16 32 128 256 512; do
        sips -z $size $size ../web/public/icons/icon-512.png --out "$iconset/icon_${size}x${size}.png" >/dev/null
        [[ $size == 512 ]] || sips -z $((size * 2)) $((size * 2)) ../web/public/icons/icon-512.png --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
    done
    iconutil -c icns "$iconset" -o target/mac/icon.icns
    python3 - "$rune/scripts" "$app" "$BUNDLE_ID" <<'PY'
import argparse, sys
from pathlib import Path
sys.path.insert(0, sys.argv[1])
import mac_app_install
args = argparse.Namespace(name="PiDurable", id=sys.argv[3], exe="PiDurable", bin="target/release/pi-durable-agent-native",
                          bundle=None, icon="target/mac/icon.icns", scheme=None,
                          mic="Dictation records your voice and sends it to your Pi Durable server to transcribe.")
mac_app_install.build(Path(sys.argv[2]), args)
PY
    codesign --verify --strict "$app" || die "the bundle's signature does not verify"
    echo "build mac: $app, $(codesign -dvv "$app" 2>&1 | sed -n 's/^Authority=//p' | head -1 | grep . || echo ad hoc)"

    [[ $INSTALL == 1 ]] || return 0
    osascript -e "tell application id \"$BUNDLE_ID\" to quit" 2>/dev/null || true
    # Replace the bundle only once the old copy has exited, as Rune's `quit_apps` waits; never force-quit it.
    for _ in $(seq 100); do
        pgrep -qf "^/Applications/PiDurable.app/Contents/MacOS/PiDurable( |$)" || break
        sleep 0.1
    done
    ! pgrep -qf "^/Applications/PiDurable.app/Contents/MacOS/PiDurable( |$)" || die "the running PiDurable did not quit within 10 s"
    rm -rf /Applications/PiDurable.app
    ditto "$app" /Applications/PiDurable.app
    echo "build mac: installed /Applications/PiDurable.app"
}

# Needs `cargo install cargo-xwin --locked` and `brew install zig`.
windows() {
    local target=x86_64-pc-windows-msvc
    command -v cargo-xwin >/dev/null || die "needs cargo-xwin: cargo install cargo-xwin --locked"
    command -v zig >/dev/null || die "needs zig: brew install zig"

    # Zig finds MSVC's headers and the Windows SDK only on Windows, so libghostty-vt (the terminal) fails here as
    # windows-msvc: "'stdlib.h' not found". As windows-gnu it builds from Zig's own MinGW headers, and the archive
    # imports only malloc-family CRT functions and ntdll/kernel32, which the MSVC link resolves. `ZIG` is
    # libghostty-vt-sys's override of the zig command.
    # shortcut: a Ghostty bump that adds a MinGW-only import fails the link; build as windows-msvc once Zig can.
    mkdir -p target/windows
    cat >target/windows/zig <<'SH'
#!/usr/bin/env bash
args=()
for a in "$@"; do [[ $a == -Dtarget=*-windows-msvc ]] && a=${a%msvc}gnu; args+=("$a"); done
exec zig "${args[@]}"
SH
    chmod +x target/windows/zig
    ZIG="$PWD/target/windows/zig" cargo xwin build --release --target "$target"

    EXE=target/windows/PiDurable.exe
    cp "target/$target/release/pi-durable-agent-native.exe" "$EXE"

    REV="$(git rev-parse --short HEAD)$(git diff --quiet HEAD -- . || echo -dirty)"
    export EXE ONCE REV PORT="${PORT:-8790}" HOST="$(scutil --get LocalHostName).local" IP="$(ipconfig getifaddr en0 || true)"
    exec node --input-type=module - <<'JS'
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { createServer } from "node:http";

const { EXE, ONCE, REV, PORT, HOST, IP } = process.env;
const bytes = readFileSync(EXE);
const sha = createHash("sha256").update(bytes).digest("hex");
const url = `http://${HOST}:${PORT}`;
const ps = `iwr ${url}/PiDurable.exe -OutFile $env:TEMP\\PiDurable.exe; & $env:TEMP\\PiDurable.exe`;
const page = `<!doctype html><meta name="viewport" content="width=device-width">
<title>PiDurable ${REV}</title><body style="font-family:system-ui;max-width:40rem;margin:2rem auto">
<h1>PiDurable.exe</h1>
<p>${REV} · built ${new Date().toLocaleString()} · ${(bytes.length / 1e6).toFixed(1)} MB</p>
<p><a href="/PiDurable.exe" download>Download</a></p>
<p>Or in PowerShell (downloads and runs it):</p><pre style="white-space:pre-wrap">${ps}</pre>
<p><small>sha256 ${sha}</small></p>
<form method="post" action="/stop"><button>Stop server</button></form>`;

const stop = (why) => {
    console.log(why);
    server.close();
    server.closeAllConnections();
};
const server = createServer((req, res) => {
    if (req.method === "POST" && req.url === "/stop") {
        res.end("Stopped.");
        return stop("stopped from the page");
    }
    if (req.url === "/PiDurable.exe") {
        res.writeHead(200, {
            "content-type": "application/vnd.microsoft.portable-executable",
            "content-length": bytes.length,
            "content-disposition": 'attachment; filename="PiDurable.exe"',
        });
        if (ONCE === "1") res.on("finish", () => stop("downloaded once, stopping"));
        return res.end(bytes);
    }
    res.writeHead(200, { "content-type": "text/html; charset=utf-8" }).end(page);
});
server.listen(Number(PORT), "0.0.0.0", () => {
    console.log(`Serving ${EXE} (${REV}) to the LAN:\n  ${url}${IP ? `\n  http://${IP}:${PORT}` : ""}`);
    console.log(`PowerShell: ${ps.replace(HOST, IP || HOST)}`);
});
JS
}

# Cargo never deletes old artifacts: every change of a dependency, a feature or a platform adds a copy beside the last.
clean() {
    du -sh target 2>/dev/null || true
    if [[ $ALL == 1 ]]; then cargo clean; else rm -rf target/debug target/*/debug; fi
    du -sh target 2>/dev/null || true
}

# Before every build, so target/ stops growing on its own: every platform built once is about 10 GB, so past 20 GB
# the debug builds go, and everything when that is not enough. The next build of a platform then starts from zero.
target_gb() { du -sk target 2>/dev/null | awk '{ kb = $1 } END { print int(kb / 1048576) }'; }
trim() {
    (($(target_gb) >= 20)) || return 0
    echo "build $TARGET: target/ is over 20 GB, deleting the debug builds"
    rm -rf target/debug target/*/debug
    (($(target_gb) >= 20)) || return 0
    echo "build $TARGET: still over 20 GB, cargo clean"
    cargo clean
}
[[ $TARGET == clean ]] || trim

case "$TARGET" in
    iphone) device iPhone ;;
    ipad) device iPad ;;
    sim) sim ;;
    mac) mac ;;
    windows) windows ;;
    clean) clean ;;
    *) sed -n '2,14p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 1 ;;
esac
