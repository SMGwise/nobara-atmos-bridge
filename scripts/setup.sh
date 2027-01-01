#!/bin/bash
# Adds Atmos Music Hub to the app menu. Run again if the folder moves.
set -e
DIR="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)"
APPS="${XDG_DATA_HOME:-$HOME/.local/share}/applications"

mkdir -p "$APPS"
sed "s|@DIR@|$DIR|g" "$DIR/atmos-hub.desktop" > "$APPS/atmos-hub.desktop"
echo "Atmos Music Hub added to your app menu."
