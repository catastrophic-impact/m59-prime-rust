#!/bin/bash
# Rebakes the bot navigation data from the rooms. Run inside the dev box.   bake.sh ASSETS OUT
#   ASSETS = folder with the game files (.roo), OUT = a new folder. Result: OUT/primenavdata.kod; to use it, copy it over game/kod/object/prime/primenavdata.kod
# The parsers and navGrid.ts under packages/ come from Meridian Shards. Inputs that were measured in the game are in data/.
set -euo pipefail
N="$(cd "$(dirname "$0")" && pwd)"
[ $# -eq 2 ] || { echo "usage: bake.sh ASSETS OUT"; exit 1; }
[ -e "$2" ] && { echo "$2 already exists: give a new folder"; exit 1; }
[ -n "${NODE_BIN:-}" ] && PATH="$NODE_BIN:$PATH"
A="$(cd "$1" && pwd)"; mkdir -p "$2"; O="$(cd "$2" && pwd)"
cp -a "$N/data/." "$O/"
node "$N/tools/prime/navbake.ts" --assets "$A" --kod "$N/../../kod" --out "$O/primenavdata.kod" --json "$O/navbake.json" --blocked "$O/navblocked.json" --objects "$O/navobjects.json" --relax --probe "$O/navprobe" --landings "$O/kod_exits.json" --trap "$O/trap_landings.json" --edges "$O/edge_landings.json" --noway "$O/matrix.json" > "$O/bake.log" 2>&1 || { tail -5 "$O/bake.log"; exit 1; }
echo "done: $O/primenavdata.kod"
