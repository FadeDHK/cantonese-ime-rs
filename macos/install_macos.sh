#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SRC="$ROOT/dist/JyutIME.app"
DEST="$HOME/Library/Input Methods/JyutIME.app"

if [ ! -d "$SRC" ]; then
    echo "Building JyutIME.app first..."
    bash "$ROOT/macos/build_macos.sh"
fi

mkdir -p "$HOME/Library/Input Methods"
pkill -x JyutIME 2>/dev/null || true
rm -rf "$DEST"
cp -R "$SRC" "$DEST"
codesign --verify --deep --strict "$DEST"

echo "Installed to: $DEST"
echo "Next steps:"
echo "  1. Log out and log back in (or restart System Settings)."
echo "  2. Open System Settings -> Keyboard -> Input Sources -> '+' -> Traditional Chinese -> JyutIME 粵拼."
echo "  (Your existing Squirrel / Rime installation is untouched.)"
