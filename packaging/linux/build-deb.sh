#!/bin/sh
# Build dist/radiyo_<version>_amd64.deb.
#
# Run from anywhere on a Mac: sh packaging/linux/build-deb.sh
# Needs colima, Docker and dpkg-deb (brew install colima docker dpkg).
#
# The Linux compile runs in an amd64 container. Its target folder lives in the
# `radiyo-build-target` volume, so a second run only compiles what changed.
set -eu

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
IMAGE=radiyo-linux-build
CONTAINER=radiyo-build
VOLUME=radiyo-build-target
VERSION=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$ROOT/Cargo.toml" | head -1)
OUT="$ROOT/dist/radiyo_${VERSION}_amd64.deb"
TARBALL="$ROOT/dist/radiyo-${VERSION}-linux-x86_64.tar.gz"

if ! command -v dpkg-deb >/dev/null 2>&1; then
    echo "dpkg-deb is missing. Run: brew install dpkg" >&2
    exit 1
fi
if ! colima status >/dev/null 2>&1; then
    echo "Starting the Linux machine ..."
    colima start
fi

TMP=$(mktemp -d)
cleanup() {
    docker rm -f "$CONTAINER" >/dev/null 2>&1 || true
    rm -rf "$TMP"
}
trap cleanup EXIT

if ! docker image inspect "$IMAGE" >/dev/null 2>&1; then
    echo "Building the Linux build image ..."
    docker build --platform linux/amd64 -t "$IMAGE" "$ROOT/packaging/linux/docker"
fi

# A clean copy of the source. The Mac build folders are large and of no use to
# a Linux build; cargo would also read them as package files.
rsync -a --exclude target --exclude dist --exclude .git --exclude .DS_Store \
    "$ROOT/" "$TMP/src/"

docker rm -f "$CONTAINER" >/dev/null 2>&1 || true
docker create --platform linux/amd64 --name "$CONTAINER" \
    -v "$VOLUME:/build" -e CARGO_TARGET_DIR=/build -w /src \
    "$IMAGE" sleep infinity >/dev/null
docker start "$CONTAINER" >/dev/null
docker exec "$CONTAINER" mkdir -p /src
docker cp "$TMP/src/." "$CONTAINER:/src/"

# A failed compile must not leave older packages that look current.
rm -f "$OUT" "$TARBALL"
echo "Compiling for Linux ..."
docker exec "$CONTAINER" cargo build --release
# Symbols are of no use to a user and double the download size.
docker exec "$CONTAINER" strip --strip-unneeded /build/release/radiyo
docker cp "$CONTAINER:/build/release/radiyo" "$TMP/radiyo"

# The package tree: program, menu entry, icons, documentation and control file.
PKG="$TMP/pkg"
mkdir -p "$PKG/DEBIAN" "$PKG/usr/bin" "$PKG/usr/share/applications" \
    "$PKG/usr/share/icons" "$PKG/usr/share/doc/radiyo"
install -m 755 "$TMP/radiyo" "$PKG/usr/bin/radiyo"
install -m 644 "$TMP/src/packaging/linux/radiyo.desktop" \
    "$PKG/usr/share/applications/radiyo.desktop"
cp -R "$TMP/src/packaging/linux/icons/hicolor" "$PKG/usr/share/icons/"

# Debian policy wants a machine-readable copyright and a compressed changelog.
{
    echo "Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/"
    echo "Upstream-Name: radiyo"
    echo "Files: *"
    echo "Copyright: 2026 Radiyo"
    echo "License: Apache-2.0"
    echo " On Debian systems the complete text of the Apache License 2.0 is in"
    echo ' "/usr/share/common-licenses/Apache-2.0".'
} > "$PKG/usr/share/doc/radiyo/copyright"
{
    echo "radiyo ($VERSION) unstable; urgency=medium"
    echo
    echo "  * Release $VERSION."
    echo
    echo " -- Radiyo <hello@radiyo.app>  $(date -u '+%a, %d %b %Y %H:%M:%S +0000')"
} > "$PKG/usr/share/doc/radiyo/changelog"
gzip -9n "$PKG/usr/share/doc/radiyo/changelog"

SIZE=$(du -sk "$PKG/usr" | cut -f1)
{
    echo "Package: radiyo"
    echo "Version: $VERSION"
    echo "Section: sound"
    echo "Priority: optional"
    echo "Architecture: amd64"
    echo "Maintainer: Radiyo <hello@radiyo.app>"
    echo "Installed-Size: $SIZE"
    echo "Depends: libc6 (>= 2.31), libgcc-s1, libxcb1, libxcb-xkb1, libxkbcommon0, libxkbcommon-x11-0, libasound2 (>= 1.0.16) | libasound2t64"
    echo "Recommends: libwayland-client0, libvulkan1, libegl1"
    echo "Description: Live radio for the desktop"
    echo " Radiyo is a radio player for the desktop with station search,"
    echo " genres, countries, saved stations and session recording."
} > "$PKG/DEBIAN/control"

mkdir -p "$ROOT/dist"
dpkg-deb --build --root-owner-group -Zxz "$PKG" "$OUT" >/dev/null
echo "Built $OUT"
# The tarball holds the same stripped program as the package.
sh "$ROOT/packaging/linux/build-tarball.sh" "$OUT"
