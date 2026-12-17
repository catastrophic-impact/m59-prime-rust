#!/bin/bash
# Builds the game from its source in this folder. Run inside the dev box (needs g++, bison, flex, Node 24).
#   game/build.sh OUT
# OUT must not exist yet; nothing outside it is touched and nothing is deleted. It gets:
#   OUT/rsc/  OUT/kodbase.txt  OUT/data.txt  OUT/scripts/ (the Lua; the committed copy is prime_rust/scripts/generated/)
# NODE_BIN=/path/to/node/bin if node is not on PATH.
set -euo pipefail
G="$(cd "$(dirname "$0")" && pwd)"
[ $# -eq 1 ] || { echo "usage: game/build.sh OUT"; exit 1; }
[ -e "$1" ] && { echo "$1 already exists: give a new folder"; exit 1; }
[ -n "${NODE_BIN:-}" ] && PATH="$NODE_BIN:$PATH"
for t in g++ bison flex node; do command -v "$t" >/dev/null || { echo "missing: $t"; exit 1; }; done
mkdir -p "$1"; OUT="$(cd "$1" && pwd)"; W="$OUT/work"; mkdir "$W" "$W/bc" "$OUT/rsc"
echo "compiler"
bison -d "$G/compiler/blakcomp.y" -o "$W/bc/blakcomp.tab.c" 2>"$W/bison.log" || { cat "$W/bison.log"; exit 1; }
flex -I -i -o "$W/bc/lexyy.c" "$G/compiler/blakcomp.l"
g++ -w -fpermissive -DBLAK_PLATFORM_LINUX -I "$G/compiler" -I "$W/bc" -x c++ "$G"/compiler/*.c "$W/bc/blakcomp.tab.c" "$W/bc/lexyy.c" -o "$W/bc/bc"
echo "game source"
cp -a "$G/kod" "$W/kod"
# Parents before children: a class's file sits above its subclasses' folder. With no new names in the source the compiler leaves
# kodbase.txt unchanged and the files are independent, so they compile in parallel, each worker on its own copy of kodbase.txt.
# A worker whose copy changed means new ids were handed out: then everything is compiled again one by one.
( cd "$W/kod"; find . -name '*.kod' | awk -F/ '{print NF "\t" $0}' | LC_ALL=C sort -t "$(printf '\t')" -k1,1n -k2,2 | cut -f2- ) > "$W/files"
compile() {   # compile LIST KODDIR KODBASE LOG
  local f
  while IFS= read -r f; do
    ( cd "$2/$(dirname "$f")"; "$W/bc/bc" -d -I "$2/include" -K "$3" "$(basename "$f")" > "$4" 2>&1 ) || { echo "failed: $f"; cat "$4"; return 1; }
  done < "$1"
}
N=$(nproc); pids=(); ok=1
cp -a "$W/kod" "$W/clean"
for ((i = 0; i < N; i++)); do
  awk -v n="$N" -v i="$i" 'NR % n == i' "$W/files" > "$W/files.$i"; cp "$W/kod/kodbase.txt" "$W/kodbase.$i"
  compile "$W/files.$i" "$W/kod" "$W/kodbase.$i" "$W/bc.out.$i" > "$W/err.$i" & pids+=($!)
done
for p in "${pids[@]}"; do wait "$p" || ok=0; done
# the compiler writes the file back in its own order, so compare the lines, not the bytes
want="$(LC_ALL=C sort "$W/clean/kodbase.txt" | md5sum)"
for ((i = 0; i < N; i++)); do [ "$(LC_ALL=C sort "$W/kodbase.$i" | md5sum)" = "$want" ] || ok=0; done
if [ "$ok" -eq 0 ]; then
  echo "new names or an error: compiling one by one (several minutes)"
  mv "$W/kod" "$W/parallel"; mv "$W/clean" "$W/kod"
  compile "$W/files" "$W/kod" "$W/kod/kodbase.txt" "$W/bc.out"
fi
# the compiler can report an error and still exit 0
missing=0
while IFS= read -r f; do [ -f "$W/kod/${f%.kod}.bof" ] || { echo "did not compile: $f"; missing=1; }; done < "$W/files"
[ "$missing" -eq 0 ] || exit 1
find "$W/kod" -name '*.rsc' -exec cp {} "$OUT/rsc/" \;
cp "$W/kod/kodbase.txt" "$OUT/kodbase.txt"
args=(--kod "$W/kod" --kodbase "$W/kod/kodbase.txt" --compiler "$G/compiler" --bkod "$G/compiler/bkod.h")
echo "class data"
node "$G/tools/kod2ts/gen_data.ts" "${args[@]}" --out "$OUT/data.txt"
echo "scripts"
node "$G/tools/kod2ts/gen_lua.ts" "${args[@]}" --all "$OUT/scripts"
echo "done: $OUT"
