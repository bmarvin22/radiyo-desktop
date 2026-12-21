#!/bin/sh
# Build Radiyo.app from the release binary.
# Run from the repository root: sh packaging/macos/make-app.sh
set -e

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
APP="$ROOT/dist/Radiyo.app"
BIN="$ROOT/target/release/radiyo"

if [ ! -f "$BIN" ]; then
    echo "Build the release binary first: cargo build --release" >&2
    exit 1
fi

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/radiyo"

cat > "$APP/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>Radiyo</string>
    <key>CFBundleDisplayName</key><string>Radiyo</string>
    <key>CFBundleIdentifier</key><string>app.radiyo.desktop</string>
    <key>CFBundleVersion</key><string>1.0.0</string>
    <key>CFBundleShortVersionString</key><string>1.0.0</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleExecutable</key><string>radiyo</string>
    <key>CFBundleIconFile</key><string>radiyo</string>
    <key>LSMinimumSystemVersion</key><string>13.0</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSPrincipalClass</key><string>NSApplication</string>
</dict>
</plist>
PLIST

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' 0
ICONSET="$TMP/radiyo.iconset"
mkdir -p "$ICONSET"
for size in 16 32 64 128 256 512; do
    sips -z "$size" "$size" "$ROOT/assets/branding/app-icon.png" \
        --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
    double=$((size * 2))
    sips -z "$double" "$double" "$ROOT/assets/branding/app-icon.png" \
        --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/radiyo.icns"

# Ad-hoc sign the bundle so its contents are sealed.
codesign --force --sign - "$APP"

echo "Built $APP"
