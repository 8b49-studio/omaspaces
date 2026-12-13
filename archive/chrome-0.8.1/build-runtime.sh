#!/usr/bin/env bash
# The source installer runs all phases. Arch prepares dependencies before build().
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
read -r commit checksum < "$here/cairn.lock"

prepare_host() (
  cd "$1"
  patch --batch --fuzz=0 -Np1 -i "$here/background-agent.patch"
  patch --batch --fuzz=0 -Np1 -i "$here/runtime.patch"
  cd package/cairn
  npm ci --ignore-scripts --include=dev --no-audit --no-fund
)

build_host() (
  dest=$(cd "$2" && pwd)
  cd "$1/package/cairn"
  /usr/bin/node scripts/build.mjs
  cp -R dist/out "$dest/"
  cp ../../LICENSE ../../NOTICE "$dest/"
  install -m644 node_modules/acorn/LICENSE "$dest/LICENSE.acorn"
  echo "$commit" > "$dest/UPSTREAM"
)

check_host() (
  cd "$1/package/cairn"
  ./node_modules/.bin/tsc --noEmit || exit 1
  /usr/bin/node --test src/{linux/{host,task-spaces,profiles,transport,client,launcher},driver/observe,helpers,page-model}.test.mjs
)

case "$1" in
  --prepare) prepare_host "$2" ;;
  --build) build_host "$2" "$3" ;;
  --check) check_host "$2" ;;
  *)
    work=$(mktemp -d /var/tmp/omaspaces-build.XXXXXXXX)
    trap 'rm -rf "$work"' EXIT
    curl -fsSL --retry 2 "https://codeload.github.com/tomato991/cairn-browser/tar.gz/$commit" -o "$work/cairn.tar.gz"
    (cd "$work" && echo "$checksum  cairn.tar.gz" | sha256sum -c -)
    mkdir "$work/source"
    tar -xf "$work/cairn.tar.gz" --strip-components=1 -C "$work/source"
    prepare_host "$work/source"
    build_host "$work/source" "$1"
    check_host "$work/source" > "$work/tests.log" || { tail -100 "$work/tests.log" >&2; exit 1; }
    tail -8 "$work/tests.log"
    ;;
esac
