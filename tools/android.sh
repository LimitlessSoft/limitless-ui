#!/bin/bash
#
# Build the demo as an Android app, install it on the connected phone or
# emulator and open it. With no device, starts the first emulator there is.
#
# Usage: tools/android.sh [--log] [--build-only]
#
#   --log         keep printing what the app prints (Ctrl+C to stop)
#   --build-only  just make target/android/limitless-ui-demo.apk, for
#                 phones (arm64) and emulators (x86_64)
#
# Needs the Android SDK (ANDROID_HOME, default ~/Android/Sdk) with
# build-tools, a platform and the NDK; Java; and cargo-ndk with the Rust
# targets aarch64-linux-android and x86_64-linux-android.
# tools/release/android-sdk.sh installs the SDK parts.
#
# Signs with Android's debug key. For a release, ANDROID_KEYSTORE and
# ANDROID_KEYSTORE_PASSWORD name another keystore (one key in it).

set -euo pipefail

LOG=0
BUILD_ONLY=0
for arg in "$@"; do
    case "$arg" in
        --log) LOG=1 ;;
        --build-only) BUILD_ONLY=1 ;;
        *) echo "usage: $0 [--log] [--build-only]" >&2; exit 1 ;;
    esac
done

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PACKAGE="com.limitlesssoft.limitlessui.demo"
MIN_SDK=26

export ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/Sdk}"
if [ -z "${JAVA_HOME:-}" ] && [ -d "$HOME/Android/jdk" ]; then
    export JAVA_HOME="$HOME/Android/jdk"
fi
if [ -n "${JAVA_HOME:-}" ]; then
    PATH="$JAVA_HOME/bin:$PATH"
fi

# The newest installed version of an SDK part.
newest() { { find "$ANDROID_HOME/$1" -mindepth 1 -maxdepth 1 2>/dev/null || true; } | sort -V | tail -1; }
BUILD_TOOLS="$(newest build-tools)"
PLATFORM="$(newest platforms)"
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$(newest ndk)}"
ADB="$ANDROID_HOME/platform-tools/adb"
if [ -z "$BUILD_TOOLS" ] || [ -z "$PLATFORM" ] || [ -z "$ANDROID_NDK_HOME" ]; then
    echo "error: no build-tools, platform or NDK in $ANDROID_HOME" >&2
    exit 1
fi

if [ "$BUILD_ONLY" = 1 ]; then
    ABIS=(arm64-v8a x86_64)
else
    if ! "$ADB" get-state >/dev/null 2>&1; then
        AVD="$("$ANDROID_HOME/emulator/emulator" -list-avds 2>/dev/null | head -1)"
        if [ -z "$AVD" ]; then
            echo "error: no device connected and no emulator set up" >&2
            exit 1
        fi
        echo "==> starting the emulator $AVD"
        nohup "$ANDROID_HOME/emulator/emulator" -avd "$AVD" -gpu host >/dev/null 2>&1 &
        "$ADB" wait-for-device
        until [ "$("$ADB" shell getprop sys.boot_completed | tr -d '\r')" = 1 ]; do sleep 1; done
    fi
    ABIS=("$("$ADB" shell getprop ro.product.cpu.abi | tr -d '\r')")
fi

OUT="${CARGO_TARGET_DIR:-$ROOT/target}/android"
rm -rf "$OUT/apk"
mkdir -p "$OUT/apk"

echo "==> building for ${ABIS[*]}"
TARGETS=()
for abi in "${ABIS[@]}"; do TARGETS+=(-t "$abi"); done
(cd "$ROOT" && CARGO_PROFILE_RELEASE_STRIP=true cargo ndk "${TARGETS[@]}" -P "$MIN_SDK" -o "$OUT/apk/lib" \
    build --release ${CI:+--locked} -p limitless-ui-demo-android)

echo "==> packing the APK"
# 1.2.3 is version code 1002003: Android only updates to an equal or higher one.
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)"
IFS=. read -r major minor patch <<< "${VERSION%%[-+]*}"
"$BUILD_TOOLS/aapt2" link -o "$OUT/unaligned.apk" -I "$PLATFORM/android.jar" \
    --version-name "$VERSION" --version-code $((major * 1000000 + minor * 1000 + patch)) \
    --manifest "$ROOT/demos/android/AndroidManifest.xml"
# Uncompressed and page-aligned, so Android can map the library as it is.
jar --update --no-compress --no-manifest --file "$OUT/unaligned.apk" -C "$OUT/apk" lib
APK="$OUT/limitless-ui-demo.apk"
"$BUILD_TOOLS/zipalign" -f -P 16 4 "$OUT/unaligned.apk" "$APK"

KEYSTORE="${ANDROID_KEYSTORE:-}"
if [ -z "$KEYSTORE" ]; then
    # The key every Android tool signs test builds with.
    KEYSTORE="$HOME/.android/debug.keystore"
    ANDROID_KEYSTORE_PASSWORD=android
    if [ ! -f "$KEYSTORE" ]; then
        mkdir -p "$(dirname "$KEYSTORE")"
        keytool -genkeypair -keystore "$KEYSTORE" -storepass android -keypass android -alias androiddebugkey \
            -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Android Debug,O=Android,C=US"
    fi
fi
export ANDROID_KEYSTORE_PASSWORD
"$BUILD_TOOLS/apksigner" sign --ks "$KEYSTORE" --ks-pass env:ANDROID_KEYSTORE_PASSWORD "$APK"
echo "    $APK ($(du -h "$APK" | cut -f1))"

if [ "$BUILD_ONLY" = 1 ]; then
    exit 0
fi

echo "==> installing and opening"
"$ADB" install -r "$APK"
"$ADB" logcat -c
"$ADB" shell am start -S -n "$PACKAGE/android.app.NativeActivity" >/dev/null
if [ "$LOG" = 1 ]; then
    "$ADB" logcat -s RustStdoutStderr:V AndroidRuntime:E DEBUG:F
fi
