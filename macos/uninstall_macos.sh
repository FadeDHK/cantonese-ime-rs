#!/usr/bin/env bash
set -euo pipefail

DEST="$HOME/Library/Input Methods/JyutIME.app"
DATA_DIR="$HOME/Library/Application Support/JyutIME"
LSREGISTER="/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"
PURGE_DATA=0

for arg in "$@"; do
    case "$arg" in
        --purge-data)
            PURGE_DATA=1
            ;;
        -h|--help)
            echo "Usage: $(basename "$0") [--purge-data]"
            echo "  Removes $DEST while preserving user data in $DATA_DIR by default."
            echo "  Pass --purge-data to also delete $DATA_DIR."
            exit 0
            ;;
        *)
            echo "Unknown option: $arg" >&2
            echo "Usage: $(basename "$0") [--purge-data]" >&2
            exit 1
            ;;
    esac
done

# Stop running JyutIME instance and wait cleanly up to 3 seconds
if pkill -x JyutIME 2>/dev/null; then
    for _ in $(seq 1 30); do
        pgrep -x JyutIME >/dev/null 2>&1 || break
        sleep 0.1
    done
    pkill -9 -x JyutIME 2>/dev/null || true
fi

if [ -d "$DEST" ]; then
    if [ -x "$LSREGISTER" ]; then
        "$LSREGISTER" -u "$DEST" 2>/dev/null || true
    fi
    rm -rf "$DEST"
    echo "Removed: $DEST"
else
    echo "Not found (already removed): $DEST"
fi

# Refresh macOS input menu agents and LaunchServices database
if [ -x "$LSREGISTER" ]; then
    "$LSREGISTER" -f "$HOME/Library/Input Methods" 2>/dev/null || true
fi
killall TextInputMenuAgent TextInputSwitcher 2>/dev/null || true
sleep 0.5
open -a /System/Library/CoreServices/TextInputMenuAgent.app 2>/dev/null || true

if [ "$PURGE_DATA" -eq 1 ]; then
    if [ -d "$DATA_DIR" ]; then
        rm -rf "$DATA_DIR"
        echo "Removed user data: $DATA_DIR"
    else
        echo "User data directory not found: $DATA_DIR"
    fi
else
    echo "Preserved user data: $DATA_DIR (pass --purge-data to remove it)."
fi

echo "Uninstall complete. You may need to log out and back in if JyutIME remains listed in Input Sources."
