#!/usr/bin/env bash
# Build the isolated JS host. The original CLI and Chrome profiles stay in place.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
dest=$(cd "$1" && pwd)
commit=207fcc7d9043d3fe917c7d5317a64d6ce7a2d0a7
base="$here/background-agent.patch"
work=$(mktemp -d /var/tmp/omaspaces-build.XXXXXXXX)
trap 'rm -rf "$work"' EXIT
git init -q "$work"
git -C "$work" fetch -q --depth 1 https://github.com/tomato991/cairn-browser "$commit"
git -C "$work" checkout -q "$commit"
git -C "$work" apply "$base"
git -C "$work" apply "$here/runtime.patch"
cd "$work/package/cairn"
npm ci --ignore-scripts --include=dev --no-audit --no-fund
/usr/bin/node scripts/build.mjs >"$work/build.log" 2>&1 || { cat "$work/build.log" >&2; exit 1; }
./node_modules/.bin/tsc --noEmit
/usr/bin/node --test src/{linux/{host,task-spaces,profiles,transport,client,launcher},driver/observe,helpers,page-model}.test.mjs >"$work/tests.log" ||
  { tail -100 "$work/tests.log" >&2; exit 1; }
tail -8 "$work/tests.log"
cp -R dist/out "$dest/"
cp "$work/LICENSE" "$work/NOTICE" "$dest/"
echo "$commit" >"$dest/UPSTREAM"
