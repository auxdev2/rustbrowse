#!/bin/sh
# Put rustbrowse in the application menu, with its icon.
set -eu

HERE=$(cd "$(dirname "$0")" && pwd)
BIN_DIR="$HOME/.local/bin"
APPS_DIR="$HOME/.local/share/applications"
ICON_DIR="$HOME/.local/share/icons/hicolor/256x256/apps"

mkdir -p "$BIN_DIR" "$APPS_DIR" "$ICON_DIR"

cp "$HERE/rustbrowse-term" "$BIN_DIR/rustbrowse-term"
chmod +x "$BIN_DIR/rustbrowse-term"

cp "$HERE/rustbrowse.png" "$ICON_DIR/rustbrowse.png"
cp "$HERE/rustbrowse.desktop" "$APPS_DIR/rustbrowse.desktop"
chmod +x "$APPS_DIR/rustbrowse.desktop"

gtk-update-icon-cache -f -t "$HOME/.local/share/icons/hicolor" 2>/dev/null || true
update-desktop-database "$APPS_DIR" 2>/dev/null || true

echo "rustbrowse is in your application menu."
echo "It needs the binary on your PATH: cargo install --path ."
