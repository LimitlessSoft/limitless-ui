#!/bin/bash
#
# Install the parts of the Android SDK that tools/android.sh builds with, into
# ANDROID_HOME (default ~/Android/Sdk), without root. About 2.5 GB. No
# emulator. Accepts Google's SDK licences.
#
# Usage: tools/release/android-sdk.sh
#
# Needs Java 17 or newer (with `jar`) and curl.

set -euo pipefail

TOOLS=17093898
TOOLS_SHA256=c71a5ad028f8cd0ed744b0876beb0007f93d082a7ba3e215685bb2b6420da9d3
PARTS=("platforms;android-36" "build-tools;36.0.0" "ndk;28.2.13676358")

export ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/Sdk}"
if [ -n "${JAVA_HOME:-}" ]; then
    PATH="$JAVA_HOME/bin:$PATH"
fi

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$ANDROID_HOME"

curl -sSfL --retry 3 -o "$WORK/tools.zip" \
    "https://dl.google.com/android/repository/commandlinetools-linux-${TOOLS}_latest.zip"
echo "$TOOLS_SHA256  $WORK/tools.zip" | sha256sum --check --quiet
# jar, because our CI runners have no unzip. It drops the executable bits.
(cd "$WORK" && jar --extract --file tools.zip)
chmod +x "$WORK"/cmdline-tools/bin/*

# `yes` is cut off when sdkmanager has read enough, which isn't an error.
{ yes || true; } 2>/dev/null |
    "$WORK/cmdline-tools/bin/sdkmanager" --sdk_root="$ANDROID_HOME" --install "${PARTS[@]}"

echo "Android SDK in $ANDROID_HOME: ${PARTS[*]}"
