#!/bin/bash
# Builds Meridian 59 Prime into the play/ folder next to this script. Run it inside Ubuntu 22.04 (a distrobox is fine); see README.md.
#   ./setup.sh          everything (safe to run again after pulling changes; your saved worlds are kept)
#   ./setup.sh tools    only download Rust and Node into .tools/
# Nothing is installed outside this folder, and nothing is deleted: what a new build replaces is moved to play/previous/.
set -euo pipefail
R="$(cd "$(dirname "$0")" && pwd)"; cd "$R"
RUST=1.100.1

missing=()
for t in gcc g++ make bison flex curl xz ar tar sha256sum; do command -v "$t" >/dev/null || missing+=("$t"); done
if [ ${#missing[@]} -gt 0 ]; then
  echo "Missing: ${missing[*]}"
  echo "On Ubuntu 22.04:  sudo apt update && sudo apt install -y build-essential bison flex curl xz-utils binutils ca-certificates"
  exit 1
fi

mkdir -p .tools/node .build
export RUSTUP_HOME="$R/.tools/rustup" CARGO_HOME="$R/.tools/cargo"
if [ ! -x "$CARGO_HOME/bin/cargo" ]; then
  echo "== downloading Rust $RUST"
  curl -fsSL -o .tools/rustup-init https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu/rustup-init
  want="$(curl -fsSL https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu/rustup-init.sha256 | awk '{print $1}')"
  [ "$(sha256sum .tools/rustup-init | cut -d' ' -f1)" = "$want" ] || { echo "the Rust download is damaged (checksum)"; exit 1; }
  chmod +x .tools/rustup-init
  .tools/rustup-init -y --no-modify-path --profile minimal --default-toolchain "$RUST"
fi
if ! ls .tools/node/node-v*-linux-x64/bin/node >/dev/null 2>&1; then
  echo "== downloading Node 24"
  base=https://nodejs.org/dist/latest-v24.x
  read -r want file < <(curl -fsSL "$base/SHASUMS256.txt" | grep 'linux-x64.tar.xz$')
  curl -fL -o ".tools/node/$file" "$base/$file"
  [ "$(sha256sum ".tools/node/$file" | cut -d' ' -f1)" = "$want" ] || { echo "the Node download is damaged (checksum)"; exit 1; }
  tar -xJf ".tools/node/$file" -C .tools/node
fi
NODE_BIN="$(dirname "$(ls -d "$R"/.tools/node/node-v*-linux-x64/bin/node | tail -1)")"
export NODE_BIN PATH="$CARGO_HOME/bin:$NODE_BIN:$PATH"
[ "${1:-}" = tools ] && { echo "tools ready"; exit 0; }

T="$(date +%Y%m%d-%H%M%S)"; B="$R/.build/$T"; mkdir "$B"
if [ ! -f play/assets/manifest.json ]; then
  echo "== downloading the art and sounds"
  game/get_assets.sh "$B/download"
  mkdir -p play && mv "$B/download/assets" play/assets
fi

echo "== building the game, the server and the client (a few minutes)"
( game/build.sh "$B/game" > "$B/game.log" 2>&1 ) & a=$!
( cd prime_rust && CARGO_TARGET_DIR="$R/.build/target-server" cargo build --release --frozen > "$B/server.log" 2>&1 ) & b=$!
( cd prime_rust_client && CARGO_TARGET_DIR="$R/.build/target-client" cargo build --release --frozen > "$B/client.log" 2>&1 ) & c=$!
ok=1
wait $a || { echo "the game did not build:"; tail -15 "$B/game.log"; ok=0; }
wait $b || { echo "the server did not build:"; tail -15 "$B/server.log"; ok=0; }
wait $c || { echo "the client did not build:"; tail -15 "$B/client.log"; ok=0; }
[ "$ok" -eq 1 ] || exit 1

mkdir "$B/game/rooms" && cp play/assets/*.roo "$B/game/rooms/"
cp .build/target-server/release/prime_rust "$B/game/"
cp .build/target-client/release/prime_rust_client .build/target-client/release/launcher "$B/game/"
mkdir -p play/save play/pathgrids "play/previous/$T"
for x in prime_rust prime_rust_client launcher rsc rooms kodbase.txt data.txt scripts; do
  [ -e "play/$x" ] && mv "play/$x" "play/previous/$T/"
  mv "$B/game/$x" "play/$x"
done
echo
echo "Ready. Start it with:  ./play.sh"
