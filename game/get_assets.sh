#!/bin/bash
# Downloads the game files (art, sounds, rooms; about 383 MB) from this project's releases page. They are not under the GPL: see NOTICE.md.
#   game/get_assets.sh OUT      OUT must not exist yet; the game files end up in OUT/assets. Needs curl, tar, xz.
# One fixed file, checked by SHA-256. New game files = a new release tag, URL and checksum here.
set -euo pipefail
URL="${M59_ASSETS_URL:-https://github.com/catastrophic-impact/m59-prime-rust/releases/download/assets-v1/m59-prime-assets-v1.tar.xz}"
SHA="50e33cd5be021f601f40050d2efb424d035b7c20843a2cacbb8b1e029f125cf1"
[ $# -eq 1 ] || { echo "usage: game/get_assets.sh OUT"; exit 1; }
[ -e "$1" ] && { echo "$1 already exists: give a new folder"; exit 1; }
for t in curl tar xz sha256sum; do command -v "$t" >/dev/null || { echo "missing: $t"; exit 1; }; done
mkdir -p "$1"; OUT="$(cd "$1" && pwd)"; F="$OUT/download.tar.xz"
curl -fL -o "$F" "$URL"
[ "$(sha256sum "$F" | cut -d' ' -f1)" = "$SHA" ] || { echo "the download does not match the expected checksum, not using it: $F"; exit 1; }
tar -xJf "$F" -C "$OUT"
[ -f "$OUT/assets/manifest.json" ] || { echo "the game files are missing from the download"; exit 1; }
echo "done: $OUT/assets   (the download is $F and can be deleted)"
