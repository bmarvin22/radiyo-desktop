#!/bin/sh
# Build dist/radiyo_<version>-windows-x86_64.zip.
#
# Run from anywhere on a Mac: sh packaging/windows/build.sh
# Needs colima, Docker, zip and the x86_64-pc-windows-gnu Rust target
# (rustup target add x86_64-pc-windows-gnu).
#
# A Windows release embeds 16 precompiled Direct3D 11 shaders (.cso). GPUI's
# build script compiles them with fxc.exe from the Windows SDK, which runs only
# on Windows. This script runs Microsoft's fxc.exe and d3dcompiler_47.dll from
# the official Microsoft.Windows.SDK.CPP package under Wine in a Linux
# container. The compiled shaders stay in target/win-shaders/<hash>, keyed by
# the GPUI shader source, so a rebuild after a code change skips Wine and the
# download.
set -eu

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
VERSION=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$ROOT/Cargo.toml" | head -1)
TARGET=x86_64-pc-windows-gnu
NAME="radiyo-${VERSION}-windows-x86_64"
OUT="$ROOT/dist/${NAME}.zip"
IMAGE=debian:bookworm-slim
CONTAINER=radiyo-win-fxc
SDK_VERSION=10.0.26100.9457
SDK_FILE="microsoft.windows.sdk.cpp.${SDK_VERSION}.nupkg"
SDK_URL="https://api.nuget.org/v3-flatcontainer/microsoft.windows.sdk.cpp/${SDK_VERSION}/${SDK_FILE}"

if ! command -v zip >/dev/null 2>&1; then
    echo "zip is missing." >&2
    exit 1
fi

# The shader source belongs to the GPUI renderer crate named in Cargo.lock.
RENDERER=$(sed -n '/^name = "gpui_renderer_d3d11"$/{n;s/^version = "\(.*\)"$/\1/p;}' "$ROOT/Cargo.lock" | head -1)
HLSL=$(ls -d "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/gpui_renderer_d3d11-"$RENDERER"/src/shaders.hlsl 2>/dev/null | head -1 || true)
if [ -z "$RENDERER" ] || [ -z "$HLSL" ] || [ ! -f "$HLSL" ]; then
    echo "The GPUI shader source is missing. Run: cargo fetch --target $TARGET" >&2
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

HASH=$( (shasum -a 256 "$HLSL"; echo "$SDK_VERSION") | shasum -a 256 | cut -d' ' -f1 | cut -c1-16)
SHADERS="$ROOT/target/win-shaders/$HASH"
if [ ! -f "$SHADERS/complete" ]; then
    echo "Compiling the GPUI shaders with Microsoft fxc ..."
    docker rm -f "$CONTAINER" >/dev/null 2>&1 || true
    docker run -d --name "$CONTAINER" --platform linux/amd64 "$IMAGE" sleep infinity >/dev/null
    docker exec "$CONTAINER" sh -c \
        'apt-get update -qq && apt-get install -y -qq --no-install-recommends wine64 curl unzip ca-certificates >/dev/null'

    cat > "$TMP/shaders.sh" <<'SHADERS_EOF'
set -eu
mkdir -p /work/out
cd /work
curl -sSL --max-time 300 -o sdk.nupkg "$SDK_URL"
unzip -q -o sdk.nupkg 'c/bin/10.0.26100.0/x64/fxc.exe' 'c/Redist/D3D/x64/d3dcompiler_47.dll'
cp c/bin/10.0.26100.0/x64/fxc.exe .
cp c/Redist/D3D/x64/d3dcompiler_47.dll .
cp /input/shaders.hlsl shaders.hlsl
export WINEPREFIX=/tmp/wineprefix WINEDEBUG=-all WINEDLLOVERRIDES=d3dcompiler_47=n DISPLAY=
wine64() { /usr/lib/wine/wine64 "$@"; }
# First start sets up the Wine prefix. It needs no display.
wine64 fxc.exe /nologo /? >/dev/null 2>&1 || true
for m in quad opaque_quad shadow path_tile underline monochrome_sprite subpixel_sprite polychrome_sprite; do
    for pair in vertex:vs fragment:ps; do
        e=${pair%%:*}
        s=${pair##*:}
        wine64 fxc.exe /nologo /T "${s}_4_1" /E "${m}_${e}" /Fo "out/${m}_${s}.cso" /O3 shaders.hlsl
    done
done
touch out/complete
SHADERS_EOF

    docker exec "$CONTAINER" mkdir -p /input /work
    docker cp "$HLSL" "$CONTAINER:/input/shaders.hlsl"
    docker cp "$TMP/shaders.sh" "$CONTAINER:/tmp/shaders.sh"
    docker exec -e SDK_URL="$SDK_URL" "$CONTAINER" sh /tmp/shaders.sh
    rm -rf "$SHADERS"
    mkdir -p "$SHADERS"
    docker cp "$CONTAINER:/work/out/." "$SHADERS/"
    docker rm -f "$CONTAINER" >/dev/null 2>&1 || true
fi

# A failed build must not leave an older package that looks current.
rm -f "$OUT"
echo "Compiling for Windows ..."
(cd "$ROOT" && GPUI_SHADERS_DIR="$SHADERS" cargo build --release --target "$TARGET")

EXE="$ROOT/target/$TARGET/release/radiyo.exe"
if [ ! -f "$EXE" ]; then
    echo "The Windows program was not built: $EXE is missing" >&2
    exit 1
fi
mkdir -p "$TMP/pkg/$NAME" "$ROOT/dist"
cp "$EXE" "$TMP/pkg/$NAME/radiyo.exe"
(cd "$TMP/pkg" && COPYFILE_DISABLE=1 zip -q -r -9 -X "$OUT" "$NAME")
echo "Built $OUT"
