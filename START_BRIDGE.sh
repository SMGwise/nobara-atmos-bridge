#!/bin/bash
# Starts the bridge from wherever this folder is, building it the first time.
set -e
cd "$(dirname "$(readlink -f "$0")")"

if [ ! -f atmos-bridge ]; then
    if ! command -v cargo > /dev/null; then
        echo "atmos-bridge is not built yet. Install Rust first: sudo dnf install cargo"
        exit 1
    fi
    cargo build --release --locked
    cp target/release/atmos-bridge .
fi

exec ./atmos-bridge
