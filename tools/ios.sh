#!/bin/bash
#
# Build the demo as an iOS app, install it in the simulator and open it. Only
# on a Mac. With no simulator running, starts the first iPhone there is.
#
# Usage: tools/ios.sh [--device] [--log] [--build-only]
#
#   --device      on the connected iPhone or iPad instead of the simulator
#   --log         keep printing what the app prints (Ctrl+C to stop)
#   --build-only  just make the app, in target/ios/
#
# Needs Xcode with an iOS simulator, and the Rust target for it:
# aarch64-apple-ios-sim, or x86_64-apple-ios on an Intel Mac.
#
# A device only runs apps signed by a team it knows, so --device also needs
# the Rust target aarch64-apple-ios and
#
#   IOS_TEAM_ID        your team's ID, as in Xcode's or Apple's account pages
#
# and, where the defaults don't fit:
#
#   IOS_BUNDLE_ID      the app's ID (com.limitlesssoft.limitlessui.demo)
#   IOS_PROFILE        the provisioning profile (the newest one on this Mac
#                      for that team and ID)
#   IOS_SIGN_IDENTITY  the certificate ("Apple Development")
#   IOS_DEVICE         the device's identifier (the first one connected)
#
# To get a profile, run any app with that team and bundle ID on the device
# from Xcode once.
#
# IOS_FONT=/path/to/font.ttf puts that font into the app, to use instead of
# the system's.

set -euo pipefail

DEVICE=0
LOG=0
BUILD_ONLY=0
for arg in "$@"; do
    case "$arg" in
        --device) DEVICE=1 ;;
        --log) LOG=1 ;;
        --build-only) BUILD_ONLY=1 ;;
        *) echo "usage: $0 [--device] [--log] [--build-only]" >&2; exit 1 ;;
    esac
done

fail() { echo "error: $*" >&2; exit 1; }

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BUNDLE_ID="${IOS_BUNDLE_ID:-com.limitlesssoft.limitlessui.demo}"
BINARY="limitless-ui-demo-ios"
export IPHONEOS_DEPLOYMENT_TARGET=15.0

[ "$(uname -s)" = Darwin ] || fail "iOS apps can only be built on a Mac, with Xcode"
if [ "$DEVICE" = 1 ]; then
    SDK=iphoneos PLATFORM=iPhoneOS TARGET=aarch64-apple-ios
    [ -n "${IOS_TEAM_ID:-}" ] || fail "set IOS_TEAM_ID to the team to sign with (see the top of $0)"
else
    SDK=iphonesimulator PLATFORM=iPhoneSimulator
    if [ "$(uname -m)" = arm64 ]; then TARGET=aarch64-apple-ios-sim; else TARGET=x86_64-apple-ios; fi
fi
xcrun --sdk "$SDK" --show-sdk-path >/dev/null 2>&1 ||
    fail "no iOS SDK. Install Xcode from the App Store, open it once, then:
    sudo xcode-select --switch /Applications/Xcode.app"
[ -d "$(rustc --print sysroot)/lib/rustlib/$TARGET" ] || fail "run: rustup target add $TARGET"

# The newest profile for our team and app, unless one is named.
find_profile() {
    local file id
    while IFS= read -r file; do
        security cms -D -i "$file" >"$OUT/profile.plist" 2>/dev/null || continue
        id="$(/usr/libexec/PlistBuddy -c 'Print :Entitlements:application-identifier' "$OUT/profile.plist" 2>/dev/null)" ||
            continue
        if [ "$id" = "$IOS_TEAM_ID.$BUNDLE_ID" ] || [ "$id" = "$IOS_TEAM_ID.*" ]; then
            echo "$file"
            return
        fi
    done < <(ls -t "$HOME/Library/Developer/Xcode/UserData/Provisioning Profiles"/*.mobileprovision \
        "$HOME/Library/MobileDevice/Provisioning Profiles"/*.mobileprovision 2>/dev/null)
}

TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
OUT="$TARGET_DIR/ios"
mkdir -p "$OUT"
if [ "$DEVICE" = 1 ]; then
    PROFILE="${IOS_PROFILE:-$(find_profile)}"
    [ -f "$PROFILE" ] || fail "no provisioning profile for $BUNDLE_ID of team $IOS_TEAM_ID.
    Run any app with that team and bundle ID on the device from Xcode once, or set IOS_PROFILE"
fi

echo "==> building for $TARGET"
(cd "$ROOT" && CARGO_PROFILE_RELEASE_STRIP=true cargo build --release --target "$TARGET" -p "$BINARY")

echo "==> packing the app"
APP="$OUT/$PLATFORM/limitless-ui-demo.app"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)"
rm -rf "$APP"
mkdir -p "$APP"
cp "$TARGET_DIR/$TARGET/release/$BINARY" "$APP/"
sed -e "s/@BUNDLE_ID@/$BUNDLE_ID/" -e "s/@VERSION@/${VERSION%%[-+]*}/" -e "s/@PLATFORM@/$PLATFORM/" \
    -e "s/@MIN_IOS@/$IPHONEOS_DEPLOYMENT_TARGET/" "$ROOT/demos/ios/Info.plist" >"$APP/Info.plist"
if [ -n "${IOS_FONT:-}" ]; then
    cp "$IOS_FONT" "$APP/limitless-ui-font.ttf"
fi

if [ "$DEVICE" = 1 ]; then
    cp "$PROFILE" "$APP/embedded.mobileprovision"
    cat >"$OUT/entitlements.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>application-identifier</key>
    <string>$IOS_TEAM_ID.$BUNDLE_ID</string>
    <key>com.apple.developer.team-identifier</key>
    <string>$IOS_TEAM_ID</string>
    <key>get-task-allow</key>
    <true/>
</dict>
</plist>
EOF
    codesign --force --sign "${IOS_SIGN_IDENTITY:-Apple Development}" --entitlements "$OUT/entitlements.plist" "$APP"
else
    codesign --force --sign - "$APP"
fi
echo "    $APP ($(du -sh "$APP" | cut -f1))"

if [ "$BUILD_ONLY" = 1 ]; then
    exit 0
fi

echo "==> installing and opening"
if [ "$DEVICE" = 1 ]; then
    ID="${IOS_DEVICE:-}"
    if [ -z "$ID" ]; then
        xcrun devicectl list devices --json-output "$OUT/devices.json" >/dev/null
        ID="$(plutil -extract result.devices.0.identifier raw "$OUT/devices.json" 2>/dev/null)" ||
            fail "no iPhone or iPad connected"
    fi
    xcrun devicectl device install app --device "$ID" "$APP"
    if [ "$LOG" = 1 ]; then
        xcrun devicectl device process launch --terminate-existing --console --device "$ID" "$BUNDLE_ID"
    else
        xcrun devicectl device process launch --terminate-existing --device "$ID" "$BUNDLE_ID"
    fi
    exit 0
fi

# The ID of the first device simctl lists that matches.
simulator() {
    xcrun simctl list devices "$1" | grep -E "$2" |
        grep -oE '[0-9A-F]{8}-[0-9A-F]{4}-[0-9A-F]{4}-[0-9A-F]{4}-[0-9A-F]{12}' | head -1 || true
}
ID="$(simulator booted 'iPhone|iPad')"
if [ -z "$ID" ]; then
    ID="$(simulator available iPhone)"
    [ -n "$ID" ] || fail "no simulator. Add one in Xcode: Settings > Components, then Window > Devices and Simulators"
    echo "    starting a simulator"
    xcrun simctl boot "$ID"
    xcrun simctl bootstatus "$ID" >/dev/null
fi
open -a Simulator
xcrun simctl install "$ID" "$APP"
# What starts with SIMCTL_CHILD_ gets to the app, without that:
# SIMCTL_CHILD_LIMITLESS_UI_BACKEND=cpu tools/ios.sh
if [ "$LOG" = 1 ]; then
    xcrun simctl launch --terminate-running-process --console-pty "$ID" "$BUNDLE_ID"
else
    xcrun simctl launch --terminate-running-process "$ID" "$BUNDLE_ID"
fi
