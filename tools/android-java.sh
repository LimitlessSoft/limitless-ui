#!/bin/bash
#
# Compile the library's only Java class (src/platform/android/TextInput.java)
# into the text_input.dex next to it, which is part of the library. Run it
# after changing the class and commit both.
#
# Usage: tools/android-java.sh [--check]
#
#   --check  change nothing; fail if text_input.dex is out of date
#
# Needs the same Android SDK and Java as tools/android.sh. The result depends
# on their versions: use the ones in tools/release/android-sdk.sh and Java 21.

set -euo pipefail

DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../src/platform/android" && pwd)"
MIN_SDK=26

ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/Sdk}"
if [ -z "${JAVA_HOME:-}" ] && [ -d "$HOME/Android/jdk" ]; then
    export JAVA_HOME="$HOME/Android/jdk"
fi
if [ -n "${JAVA_HOME:-}" ]; then
    PATH="$JAVA_HOME/bin:$PATH"
fi
PLATFORM="$ANDROID_HOME/platforms/android-36/android.jar"
D8="$ANDROID_HOME/build-tools/36.0.0/d8"
if [ ! -f "$PLATFORM" ] || [ ! -f "$D8" ]; then
    echo "error: no platform 36 or build-tools 36.0.0 in $ANDROID_HOME" >&2
    exit 1
fi

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
javac --release 8 -Xlint:-options -cp "$PLATFORM" -d "$WORK" "$DIR/TextInput.java"
"$D8" --release --min-api "$MIN_SDK" --lib "$PLATFORM" --output "$WORK" \
    "$WORK"/com/limitlesssoft/limitlessui/*.class

if [ "${1:-}" = "--check" ]; then
    if ! cmp -s "$WORK/classes.dex" "$DIR/text_input.dex"; then
        echo "error: text_input.dex is out of date: run tools/android-java.sh and commit it" >&2
        exit 1
    fi
    echo "text_input.dex is up to date"
else
    cp "$WORK/classes.dex" "$DIR/text_input.dex"
    echo "$DIR/text_input.dex ($(wc -c < "$DIR/text_input.dex") bytes)"
fi
