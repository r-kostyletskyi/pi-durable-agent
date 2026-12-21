#!/usr/bin/env bash
# Builds the native client in release and bundles it as target/mac/PiDurable.app, with its server addresses
# built in. Usage: native/mac-app.sh [--install]
#
# --install copies the bundle to /Applications, quitting a running copy first. Overrides: BUNDLE_ID,
# MAC_APP_SIGN (a codesign identity, or `-` for ad hoc), PI_DURABLE_LOCAL_URL (default
# http://127.0.0.1:8788), PI_DURABLE_REMOTE_URL.
#
# Signing: the Apple Development identity in the keychain when there is one, else ad hoc. Neither can be
# notarized, which a bundle built and installed on this Mac does not need (nothing quarantines it); the identity
# keeps the signature the same from build to build, which an ad-hoc one does not.
set -euo pipefail
cd "$(dirname "$0")"

INSTALL=0
for arg in "$@"; do
    case "$arg" in
        --install) INSTALL=1 ;;
        *) echo "mac-app: unknown option $arg" >&2; exit 1 ;;
    esac
done
BUNDLE_ID="${BUNDLE_ID:-dev.vantuh.pi-durable}"
die() { echo "mac-app: $*" >&2; exit 1; }

# The addresses are compiled in (`option_env!` in src/api.rs): a Dock launch has no environment.
export PI_DURABLE_LOCAL_URL="${PI_DURABLE_LOCAL_URL:-http://127.0.0.1:8788}"
echo "mac-app: local  $PI_DURABLE_LOCAL_URL"
echo "mac-app: remote ${PI_DURABLE_REMOTE_URL:-(none)}"
cargo build --release

# Rune's own bundler, from the checkout Cargo already fetched for the pinned rev. Its `scripts/mac-app` installs
# to ~/Applications and launches the app, so its `build` (the same function) is called for the bundle alone.
rune="$(cargo metadata --format-version 1 | node -e '
    const meta = JSON.parse(require("node:fs").readFileSync(0, "utf8"));
    const rune = meta.packages.find((p) => p.name === "rune");
    process.stdout.write(require("node:path").resolve(rune.manifest_path, "../../.."));
')"
# By SHA-1, as ios-device.sh does, so two certificates with one name cannot make codesign ambiguous.
export MAC_APP_SIGN="${MAC_APP_SIGN:-$(security find-identity -v -p codesigning | awk '/"Apple Development:/ {print $2; exit}')}"
app=target/mac/PiDurable.app
rm -rf "$app"
mkdir -p target/mac
# The app icon is web's, ../web/public/icons/icon-512.png; no 512@2x, which would only upscale it.
iconset=target/mac/icon.iconset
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
echo "mac-app: $app, $(codesign -dvv "$app" 2>&1 | sed -n 's/^Authority=//p' | head -1 | grep . || echo ad hoc)"

if [[ $INSTALL == 1 ]]; then
    osascript -e "tell application id \"$BUNDLE_ID\" to quit" 2>/dev/null || true
    # Replace the bundle only once the old copy has exited, as Rune's `quit_apps` waits; never force-quit it.
    for _ in $(seq 100); do
        pgrep -qf "^/Applications/PiDurable.app/Contents/MacOS/PiDurable( |$)" || break
        sleep 0.1
    done
    ! pgrep -qf "^/Applications/PiDurable.app/Contents/MacOS/PiDurable( |$)" || die "the running PiDurable did not quit within 10 s"
    rm -rf /Applications/PiDurable.app
    ditto "$app" /Applications/PiDurable.app
    echo "mac-app: installed /Applications/PiDurable.app"
fi
