#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SRC="$ROOT/dist/JyutIME.app"
DEST="$HOME/Library/Input Methods/JyutIME.app"

if [ ! -d "$SRC" ]; then
    echo "Building JyutIME.app first..."
    bash "$ROOT/macos/build_macos.sh"
fi

LSREGISTER="/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"

mkdir -p "$HOME/Library/Input Methods"

# Stop any running JyutIME instance and wait cleanly up to 3 seconds for exit
if pkill -x JyutIME 2>/dev/null; then
    for _ in $(seq 1 30); do
        pgrep -x JyutIME >/dev/null 2>&1 || break
        sleep 0.1
    done
    pkill -9 -x JyutIME 2>/dev/null || true
fi

rm -rf "$DEST"
cp -R "$SRC" "$DEST"

# Remove Gatekeeper quarantine attribute if present (e.g. from a downloaded archive)
xattr -dr com.apple.quarantine "$DEST" 2>/dev/null || true
codesign --verify --deep --strict "$DEST"

# Re-register bundle with LaunchServices and refresh macOS input menu agents
if [ -x "$LSREGISTER" ]; then
    "$LSREGISTER" -f -R "$DEST" || true
fi
killall TextInputMenuAgent TextInputSwitcher 2>/dev/null || true
sleep 0.5
open -a /System/Library/CoreServices/TextInputMenuAgent.app 2>/dev/null || true

echo "Installed to: $DEST"
echo "Next steps:"
echo "  1. If JyutIME does not appear immediately, log out and log back in (or restart System Settings)."
echo "  2. Open System Settings -> Keyboard -> Input Sources -> '+' -> Traditional Chinese -> JyutIME."
echo "  3. Gatekeeper note: This bundle is ad-hoc signed. If downloaded as a zip and macOS blocks launch,"
echo "     run: xattr -dr com.apple.quarantine \"$DEST\""
echo "  (Your existing Squirrel / Rime installation is untouched.)"
