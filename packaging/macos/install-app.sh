#!/bin/sh
# Install dist/Radiyo.app into /Applications.
# Run from the repository root after sh packaging/macos/make-app.sh:
#   sh packaging/macos/install-app.sh
# If Radiyo is running, it is stopped and started again after the install.
set -e

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
SRC="$ROOT/dist/Radiyo.app"
DEST="/Applications/Radiyo.app"
NEW="/Applications/.Radiyo.app.new"

if [ ! -d "$SRC" ]; then
    echo "Build the app bundle first: sh packaging/macos/make-app.sh" >&2
    exit 1
fi

WAS_RUNNING=0
if pgrep -x radiyo >/dev/null 2>&1; then
    WAS_RUNNING=1
    pkill -x radiyo || true
    i=0
    while pgrep -x radiyo >/dev/null 2>&1 && [ "$i" -lt 20 ]; do
        sleep 0.25
        i=$((i + 1))
    done
    if pgrep -x radiyo >/dev/null 2>&1; then
        pkill -KILL -x radiyo || true
        sleep 0.25
    fi
fi

rm -rf "$NEW"
ditto "$SRC" "$NEW"
rm -rf "$DEST"
mv "$NEW" "$DEST"
echo "Installed $DEST"

if [ "$WAS_RUNNING" -eq 1 ]; then
    open -a "$DEST"
fi
