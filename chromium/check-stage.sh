#!/usr/bin/env bash
# Validate layout using the installed Arch Chromium as a disposable fixture.
set -euo pipefail
cd "$(dirname "$0")"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export OMA_BUILD_ROOT="$tmp"
tree="$tmp/chromium-159.0.8154.58"
out="$tree/out/Release"
mkdir -p "$out"
cp /usr/share/licenses/chromium/LICENSE "$tree/"
cp -a --reflink=auto /usr/lib/chromium/. "$out/"
mv "$out/chromium" "$out/chrome"
mv "$out/chrome-sandbox" "$out/chrome_sandbox"
cp target/release/omaspaces-chromium "$out/"
cp PKGBUILD omaspaces-chromium.{desktop,svg} "$tmp/"
cd "$tmp"
makepkg --nodeps --noarchive --noconfirm
test -x pkg/omaspaces-chromium/usr/bin/omaspaces-chromium
desktop-file-validate pkg/omaspaces-chromium/usr/share/applications/*.desktop
