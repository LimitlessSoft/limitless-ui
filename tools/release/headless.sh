#!/bin/bash
#
# Run a command inside an invisible Wayland session, on Ubuntu or Debian,
# without root: our CI runners have no display and don't allow sudo. The
# compositor (cage) and its libraries are unpacked into a temporary directory,
# not installed.
#
# Usage: tools/release/headless.sh <command> [args...]

set -euo pipefail

if [ $# -lt 1 ]; then
    echo "usage: $0 <command> [args...]" >&2
    exit 1
fi

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$WORK/lists/partial" "$WORK/archives/partial" "$WORK/root" "$WORK/runtime"
chmod 700 "$WORK/runtime"

# apt, with everything it writes kept in $WORK.
APT=(
    -qq
    -o "Dir::State::Lists=$WORK/lists"
    -o "Dir::Cache=$WORK"
    -o "Dir::Cache::Archives=$WORK/archives"
    -o "Debug::NoLocking=1"
)
apt-get "${APT[@]}" update
apt-get "${APT[@]}" --download-only --no-install-recommends -y install \
    cage xkb-data libwayland-client0 libxkbcommon0
for deb in "$WORK"/archives/*.deb; do
    dpkg-deb -x "$deb" "$WORK/root"
done

LIBS="$WORK/root/usr/lib/x86_64-linux-gnu:$WORK/root/lib/x86_64-linux-gnu"
XKB="$WORK/root/usr/share/X11/xkb"
[ -d "$XKB" ] || XKB=/usr/share/X11/xkb
CAGE="$WORK/root/usr/bin/cage"
[ -x "$CAGE" ] || CAGE="$(command -v cage)"

env -u DISPLAY -u WAYLAND_DISPLAY \
    LD_LIBRARY_PATH="$LIBS${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" \
    XDG_RUNTIME_DIR="$WORK/runtime" \
    XKB_CONFIG_ROOT="$XKB" \
    WLR_BACKENDS=headless \
    WLR_RENDERER=pixman \
    WLR_LIBINPUT_NO_DEVICES=1 \
    "$CAGE" -- "$@"
