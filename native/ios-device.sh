#!/usr/bin/env bash
# Builds the native client for the connected iPhone, signs it with Xcode's team profile, installs and
# launches it. Usage: native/ios-device.sh [--release] [--no-install]
#
# --no-install builds, bundles and signs only (no iPhone needed), leaving the app in target/ios/device/<profile>.
#
# Needs once: an Apple ID in Xcode (Settings → Accounts), and any Xcode iOS project with bundle id
# $BUNDLE_ID run on the iPhone, so Xcode writes the profile. A free team's profile lasts 7 days: when
# it expires, press Run in that project again. Overrides: BUNDLE_ID, DEVICE (a UDID),
# PI_DURABLE_LOCAL_URL, PI_DURABLE_REMOTE_URL.
set -euo pipefail
cd "$(dirname "$0")"

BUNDLE_ID="${BUNDLE_ID:-dev.vantuh}"
PROFILE=debug INSTALL=1
for arg in "$@"; do
    case "$arg" in
        --release) PROFILE=release ;;
        --no-install) INSTALL=0 ;;
        *) echo "ios-device: unknown option $arg" >&2; exit 1 ;;
    esac
done
die() { echo "ios-device: $*" >&2; exit 1; }

# The newest unexpired profile Xcode made for this bundle id.
profile="" best="" now="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
for f in "$HOME/Library/Developer/Xcode/UserData/Provisioning Profiles"/*.mobileprovision; do
    [[ -e "$f" ]] || continue
    plist="$(security cms -D -i "$f" 2>/dev/null)" || continue
    app_id="$(plutil -extract Entitlements.application-identifier raw -o - - <<<"$plist")"
    expires="$(plutil -extract ExpirationDate raw -o - - <<<"$plist")"
    if [[ "$app_id" == *".$BUNDLE_ID" && "$expires" > "$now" && "$expires" > "$best" ]]; then
        profile="$f" best="$expires"
    fi
done
[[ -n "$profile" ]] || die "no unexpired profile for $BUNDLE_ID: run an Xcode project with that bundle id on the iPhone once"

work="target/ios/sign"
mkdir -p "$work"
security cms -D -i "$profile" >"$work/profile.plist"
# The app gets the profile's entitlements, less the wildcard keychain group Xcode never signs with.
plutil -extract Entitlements xml1 -o "$work/entitlements.plist" "$work/profile.plist"
plutil -remove keychain-access-groups "$work/entitlements.plist" 2>/dev/null || true
# Sign with the certificate the profile names, by its SHA-1, so the right identity is used.
identity="$(plutil -extract DeveloperCertificates.0 raw -o - "$work/profile.plist" | base64 -d | shasum -a 1 | cut -d' ' -f1 | tr a-f A-F)"
security find-identity -v -p codesigning | grep -q "$identity" || die "the profile's certificate is not in the keychain"

if [[ $INSTALL == 1 && -z "${DEVICE:-}" ]]; then
    xcrun devicectl list devices --json-output "$work/devices.json" >/dev/null
    DEVICE="$(node -e '
        const { result } = JSON.parse(require("node:fs").readFileSync(process.argv[1], "utf8"));
        const phone = result.devices.find((d) => d.hardwareProperties.deviceType === "iPhone" && d.hardwareProperties.reality === "physical" && d.connectionProperties.pairingState === "paired");
        process.stdout.write(phone?.hardwareProperties.udid ?? "");
    ' "$work/devices.json")"
    [[ -n "$DEVICE" ]] || die "no paired iPhone: connect it and trust this Mac"
fi

# The app is built with its two server addresses in it (an iPhone app has no environment). Local is
# `pnpm preview:phone` on this Mac's LAN address, HTTPS once mkcert's certificate is set up; remote is
# $PI_DURABLE_REMOTE_URL when set, such as Tailscale Serve's `https://<machine>.<tailnet>.ts.net:8443`
# (docs/running.md). The app uses the first that answers, local first.
export PI_DURABLE_LOCAL_URL="${PI_DURABLE_LOCAL_URL:-https://$(ipconfig getifaddr en0):5192}"
echo "ios-device: local  $PI_DURABLE_LOCAL_URL"
echo "ios-device: remote ${PI_DURABLE_REMOTE_URL:-(none)}"
cargo build --target aarch64-apple-ios $([[ $PROFILE == release ]] && echo --release)

# Rune's own bundler, from the checkout Cargo already fetched for the pinned rev.
rune="$(cargo metadata --format-version 1 | node -e '
    const meta = JSON.parse(require("node:fs").readFileSync(0, "utf8"));
    const rune = meta.packages.find((p) => p.name === "rune");
    process.stdout.write(require("node:path").resolve(rune.manifest_path, "../../.."));
')"
app="target/ios/device/$PROFILE"
# The app icon is web's home-screen one, as an asset catalog, as Xcode builds it. 180 px is the iPhone's own size,
# so the 1024 px copy actool asks for loses nothing there.
icons=target/ios/AppIcon.xcassets
mkdir -p "$icons/AppIcon.appiconset"
sips -z 1024 1024 ../web/public/icons/apple-touch-icon.png --out "$icons/AppIcon.appiconset/icon.png" >/dev/null
echo '{"images":[{"filename":"icon.png","idiom":"universal","platform":"ios","size":"1024x1024"}],"info":{"author":"xcode","version":1}}' \
    >"$icons/AppIcon.appiconset/Contents.json"
"$rune/scripts/ios-app" -p pi-durable-agent-native --target device \
    --binary "target/aarch64-apple-ios/$PROFILE/pi-durable-agent-native" \
    --icon "$icons" --name PiDurable --bundle-id "$BUNDLE_ID" --out "$app" \
    --sign "$identity" --provisioning-profile "$profile" --entitlements "$work/entitlements.plist"
# Rune's bundler writes only a top-level CFBundleIconName, which iOS ignores: the icon shows with actool's
# CFBundleIcons, so they go in here and the bundle is signed again.
plist="$app/PiDurable.app/Info.plist"
plutil -replace CFBundleIcons -json '{"CFBundlePrimaryIcon":{"CFBundleIconFiles":["AppIcon60x60"],"CFBundleIconName":"AppIcon"}}' "$plist"
plutil -replace 'CFBundleIcons~ipad' -json '{"CFBundlePrimaryIcon":{"CFBundleIconFiles":["AppIcon60x60","AppIcon76x76"],"CFBundleIconName":"AppIcon"}}' "$plist"
# Dictation's microphone: without the key iOS ends the app at the first recording.
plutil -replace NSMicrophoneUsageDescription -string "Dictation records your voice and sends it to your Pi Durable server to transcribe." "$plist"
codesign --force --sign "$identity" --entitlements "$work/entitlements.plist" "$app/PiDurable.app"

[[ $INSTALL == 1 ]] || { echo "ios-device: built $app/PiDurable.app"; exit 0; }
xcrun devicectl device install app --device "$DEVICE" "$app/PiDurable.app"
xcrun devicectl device process launch --device "$DEVICE" --terminate-existing "$BUNDLE_ID"
