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
# simulator accepts, and --install installs and launches on the booted device.
rune="$(cargo metadata --format-version 1 | node -e '
    const meta = JSON.parse(require("node:fs").readFileSync(0, "utf8"));
    const rune = meta.packages.find((p) => p.name === "rune");
    process.stdout.write(require("node:path").resolve(rune.manifest_path, "../../.."));
')"
"$rune/scripts/ios-app" -p pi-durable-agent-native --target sim \
    --binary "target/aarch64-apple-ios-sim/$PROFILE/pi-durable-agent-native" \
    --name PiDurable --bundle-id "${BUNDLE_ID:-dev.vantuh.pi-durable}" --out "target/ios/sim/$PROFILE" --install
