#!/bin/sh
# Build dist/radiyo_<version>-linux-x86_64.tar.gz from the Debian package.
# Run from anywhere on a Mac: sh packaging/linux/build-tarball.sh [deb]
#
# build-deb.sh calls this after it builds the .deb, so the program in the
# tarball is always the same program as in the package.
set -eu

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
VERSION=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$ROOT/Cargo.toml" | head -1)
NAME="radiyo-${VERSION}-linux-x86_64"
DEB=${1:-"$ROOT/dist/radiyo_${VERSION}_amd64.deb"}
OUT="$ROOT/dist/${NAME}.tar.gz"

if [ ! -f "$DEB" ]; then
    echo "Build the package first: $DEB is missing" >&2
    exit 1
fi

TMP=$(mktemp -d)
cleanup() {
    rm -rf "$TMP"
}
trap cleanup EXIT

dpkg-deb -x "$DEB" "$TMP/pkg"
STAGE="$TMP/stage/$NAME"
mkdir -p "$STAGE"
install -m 755 "$TMP/pkg/usr/bin/radiyo" "$STAGE/radiyo"
install -m 644 "$ROOT/packaging/linux/radiyo.desktop" "$STAGE/radiyo.desktop"
install -m 755 "$ROOT/packaging/linux/install-desktop.sh" "$STAGE/install-desktop.sh"
cp -R "$ROOT/packaging/linux/icons" "$STAGE/icons"

mkdir -p "$ROOT/dist"
rm -f "$OUT"
(cd "$TMP/stage" && COPYFILE_DISABLE=1 tar -czf "$OUT" "$NAME")
echo "Built $OUT"
