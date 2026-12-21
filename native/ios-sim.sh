#!/usr/bin/env bash
# Builds the native client for the iOS Simulator and launches it on the booted one (an iPad, say). Usage:
# native/ios-sim.sh [--release]
#
# Boot one first: `xcrun simctl list devices available | grep -i ipad`, then `xcrun simctl boot <UDID>`. The
# simulator shares this Mac's network, so the app reads http://127.0.0.1:8788 (`pnpm dev`); the LAN's HTTPS
# address would need mkcert's CA installed in the simulator. Overrides: BUNDLE_ID, PI_DURABLE_LOCAL_URL,
# PI_DURABLE_REMOTE_URL. The default bundle id is dev.vantuh.pi-durable, not ios-device.sh's dev.vantuh. Screenshots: `xcrun simctl io booted screenshot target/ipad.png`.
set -euo pipefail
cd "$(dirname "$0")"

PROFILE=debug
for arg in "$@"; do
    case "$arg" in
        --release) PROFILE=release ;;
        *) echo "ios-sim: unknown option $arg" >&2; exit 1 ;;
    esac
done
export PI_DURABLE_LOCAL_URL="${PI_DURABLE_LOCAL_URL:-http://127.0.0.1:8788}"
cargo build --target aarch64-apple-ios-sim $([[ $PROFILE == release ]] && echo --release)

# Rune's own bundler, from the checkout Cargo already fetched for the pinned rev; it signs ad hoc, which the
# simulator accepts; simctl installs and launches it on the booted device.
rune="$(cargo metadata --format-version 1 | node -e '
    const meta = JSON.parse(require("node:fs").readFileSync(0, "utf8"));
    const rune = meta.packages.find((p) => p.name === "rune");
    process.stdout.write(require("node:path").resolve(rune.manifest_path, "../../.."));
')"
# The app icon is web's home-screen one, as an asset catalog, as Xcode builds it. 180 px is the iPhone's own size,
# so the 1024 px copy actool asks for loses nothing there.
icons=target/ios/AppIcon.xcassets
mkdir -p "$icons/AppIcon.appiconset"
sips -z 1024 1024 ../web/public/icons/apple-touch-icon.png --out "$icons/AppIcon.appiconset/icon.png" >/dev/null
echo '{"images":[{"filename":"icon.png","idiom":"universal","platform":"ios","size":"1024x1024"}],"info":{"author":"xcode","version":1}}' \
    >"$icons/AppIcon.appiconset/Contents.json"
"$rune/scripts/ios-app" -p pi-durable-agent-native --target sim \
    --binary "target/aarch64-apple-ios-sim/$PROFILE/pi-durable-agent-native" \
    --icon "$icons" --name PiDurable --bundle-id "${BUNDLE_ID:-dev.vantuh.pi-durable}" --out "target/ios/sim/$PROFILE"
# Rune's bundler writes only a top-level CFBundleIconName, which iOS ignores: the icon shows with actool's
# CFBundleIcons, so they go in here and the bundle is signed again.
app="target/ios/sim/$PROFILE/PiDurable.app"
plist="$app/Info.plist"
plutil -replace CFBundleIcons -json '{"CFBundlePrimaryIcon":{"CFBundleIconFiles":["AppIcon60x60"],"CFBundleIconName":"AppIcon"}}' "$plist"
plutil -replace 'CFBundleIcons~ipad' -json '{"CFBundlePrimaryIcon":{"CFBundleIconFiles":["AppIcon60x60","AppIcon76x76"],"CFBundleIconName":"AppIcon"}}' "$plist"
# Dictation's microphone: without the key iOS ends the app at the first recording.
plutil -replace NSMicrophoneUsageDescription -string "Dictation records your voice and sends it to your Pi Durable server to transcribe." "$plist"
codesign --force --sign - --timestamp=none "$app"
xcrun simctl install booted "$app"
xcrun simctl launch booted "${BUNDLE_ID:-dev.vantuh.pi-durable}"
