#!/bin/bash
# Downloads the game files (art, sounds, rooms; about 490 MB). They are other people's work and are never part of this repository.
#   game/get_assets.sh OUT      OUT must not exist yet; the game files end up in OUT/assets. Needs curl, ar (binutils), tar, xz.
# They come from one fixed release of Meridian Shards, checked by SHA-256. Change the release only on purpose: the files change between releases.
set -euo pipefail
URL="https://github.com/jboullion/meridian-shards/releases/download/v0.14.2/Meridian-Shards-0.14.2-amd64.deb"
SHA="bd31b270fe7116da5eec83819d56610c53fc4398dda61a62efa7e25abc36ca6b"
INSIDE="./opt/Meridian Shards/resources/assets"
[ $# -eq 1 ] || { echo "usage: game/get_assets.sh OUT"; exit 1; }
[ -e "$1" ] && { echo "$1 already exists: give a new folder"; exit 1; }
for t in curl ar tar xz sha256sum; do command -v "$t" >/dev/null || { echo "missing: $t"; exit 1; }; done
mkdir -p "$1"; OUT="$(cd "$1" && pwd)"; DEB="$OUT/download.deb"
curl -fL -o "$DEB" "$URL"
[ "$(sha256sum "$DEB" | cut -d' ' -f1)" = "$SHA" ] || { echo "the download does not match the expected checksum, not using it: $DEB"; exit 1; }
ar p "$DEB" data.tar.xz | tar -xJ -C "$OUT" --strip-components=4 "$INSIDE"
[ -f "$OUT/assets/manifest.json" ] || { echo "the game files are missing from the download"; exit 1; }
echo "done: $OUT/assets   (the 490 MB download is $DEB and can be deleted)"
