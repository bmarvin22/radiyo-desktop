#!/usr/bin/env bash
# Registers Radiyo with the desktop: menu entry, icon and window class.
# Run it after you put the `radiyo` binary on your PATH.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
data="${XDG_DATA_HOME:-$HOME/.local/share}"

install -d "$data/applications" "$data/icons"
cp -R "$here/icons/hicolor" "$data/icons/"
install -m644 "$here/radiyo.desktop" "$data/applications/radiyo.desktop"

if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "$data/icons/hicolor" >/dev/null 2>&1 || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$data/applications" >/dev/null 2>&1 || true
fi

echo "Radiyo added to the menu with its icon."
echo "If the taskbar still shows no icon, log out and back in."
