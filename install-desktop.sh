#!/usr/bin/env bash
set -euo pipefail

mkdir -p "$HOME/.local/share/applications" "$HOME/.local/share/icons/hicolor/scalable/apps"
cp /home/gobrowse/code/tinkercad_nowifi/assets/localcad.svg "$HOME/.local/share/icons/hicolor/scalable/apps/localcad.svg"
cp /home/gobrowse/code/tinkercad_nowifi/localcad.desktop "$HOME/.local/share/applications/localcad.desktop"
chmod +x "$HOME/.local/share/applications/localcad.desktop"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$HOME/.local/share/applications" || true
fi
if command -v kbuildsycoca6 >/dev/null 2>&1; then
    kbuildsycoca6 || true
elif command -v kbuildsycoca5 >/dev/null 2>&1; then
    kbuildsycoca5 || true
fi

echo "Installed LocalCAD to $HOME/.local/share/applications/localcad.desktop"
