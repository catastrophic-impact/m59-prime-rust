#!/bin/bash
# Opens the launcher: start the server, then press Play. Run ./setup.sh once first.
P="$(cd "$(dirname "$0")" && pwd)/play"
[ -x "$P/launcher" ] || { echo "Nothing is built yet. Run ./setup.sh first."; exit 1; }
cd "$P" && exec ./launcher --dir "$P" --client "$P/prime_rust_client" --assets "$P/assets"
