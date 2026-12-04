#!/usr/bin/env bash
# Installs the annwn icon and a desktop entry for the current user, so GNOME shows
# the icon for the window and the app can be launched from the overview.
# Usage: ./install.sh [path/to/annwn]   (default: target/release/annwn, else target/debug/annwn)
set -e
DIR="$(cd "$(dirname "$0")" && pwd)"
BIN="${1:-}"
if [ -z "$BIN" ]; then
  for c in "$DIR/target/release/annwn" "$DIR/target/debug/annwn"; do
    [ -x "$c" ] && BIN="$c" && break
  done
fi
[ -x "$BIN" ] || { echo "annwn binary not found; build it or pass its path" >&2; exit 1; }
BIN="$(readlink -f "$BIN")"

DATA="${XDG_DATA_HOME:-$HOME/.local/share}"
mkdir -p "$DATA/icons/hicolor/scalable/apps" "$DATA/applications"
cp "$DIR/assets/annwn.svg" "$DATA/icons/hicolor/scalable/apps/annwn.svg"
cat > "$DATA/applications/annwn.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=annwn
Comment=Drop-down terminal
Exec=$BIN
Icon=annwn
Terminal=false
Categories=System;TerminalEmulator;
StartupWMClass=annwn
EOF
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -f -t "$DATA/icons/hicolor" >/dev/null 2>&1 || true
command -v update-desktop-database >/dev/null && update-desktop-database "$DATA/applications" >/dev/null 2>&1 || true
echo "Installed icon and desktop entry under $DATA (binary: $BIN)"
