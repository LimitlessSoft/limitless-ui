#!/bin/bash
#
# Check that a built app starts: run it and fail if it quits within a few
# seconds (missing library or font, no window, a panic).
#
# Usage: tools/release/smoke.sh <binary> [seconds]

set -euo pipefail

if [ $# -lt 1 ]; then
    echo "usage: $0 <binary> [seconds]" >&2
    exit 1
fi

BINARY="$1"
SECONDS_UP="${2:-10}"

"$BINARY" &
PID=$!

for _ in $(seq "$SECONDS_UP"); do
    sleep 1
    if ! kill -0 "$PID" 2>/dev/null; then
        status=0
        wait "$PID" || status=$?
        echo "error: $BINARY quit on its own (exit code $status)" >&2
        exit 1
    fi
done

kill "$PID"
wait "$PID" 2>/dev/null || true
echo "OK: still running after ${SECONDS_UP}s"
