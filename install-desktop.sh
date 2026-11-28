#!/usr/bin/env bash
# Install LocalCAD into the desktop application menu (Linux).
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

if [ -x "$HERE/localcad" ]; then
    BIN="$HERE/localcad"
elif [ -x "$HERE/target/release/localcad" ]; then
    BIN="$HERE/target/release/localcad"
else
    BIN="$(command -v localcad || true)"
fi

if [ -z "$BIN" ]; then
    echo "error: localcad binary not found (build with 'cargo build --release')" >&2
    exit 1
fi

ICON="$HERE/assets/localcad.svg"
APPS="$HOME/.local/share/applications"
ICONS="$HOME/.local/share/icons/hicolor/scalable/apps"
mkdir -p "$APPS" "$ICONS"

if [ -f "$ICON" ]; then
    cp "$ICON" "$ICONS/localcad.svg"
fi

cat > "$APPS/localcad.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=LocalCAD
GenericName=3D CAD Editor
Comment=Offline, fast native 3D CAD design tool
Exec=$BIN
Icon=localcad
Terminal=false
Categories=Graphics;3DGraphics;Engineering;
StartupNotify=true
EOF
chmod +x "$APPS/localcad.desktop"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APPS" || true
fi
if command -v kbuildsycoca6 >/dev/null 2>&1; then
    kbuildsycoca6 || true
elif command -v kbuildsycoca5 >/dev/null 2>&1; then
    kbuildsycoca5 || true
fi

echo "Installed LocalCAD to $APPS/localcad.desktop"
