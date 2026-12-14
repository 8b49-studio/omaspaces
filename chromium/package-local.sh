#!/usr/bin/env bash
# Package local output in a fresh directory, then check the extracted files.
set -euo pipefail
cd "$(dirname "$0")"
export OMA_BUILD_ROOT=${OMA_BUILD_ROOT:-"$HOME/Projects/omaspaces-chromium-build"}
out="$OMA_BUILD_ROOT/chromium-159.0.8154.58/out/Release"
test -x "$out/chrome"
stage=$(mktemp -d "$OMA_BUILD_ROOT/package.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
cp PKGBUILD choose-profile.py omaspaces-chromium.{desktop,svg} "$stage/"
cd "$stage"
export PKGDEST="$stage"
makepkg --noconfirm
packages=(omaspaces-chromium-*.pkg.tar.zst)
[[ ${#packages[@]} == 1 ]]
package=${packages[0]}
pacman -Qp "$package"
mkdir verify
bsdtar -xf "$package" -C verify
desktop-file-validate verify/usr/share/applications/omaspaces-chromium.desktop
test -x verify/usr/bin/omaspaces-chromium
test -x verify/usr/lib/omaspaces-chromium/choose-profile.py
cmp choose-profile.py verify/usr/lib/omaspaces-chromium/choose-profile.py
for bin in chrome omaspaces-chromium; do
  cmp "$out/$bin" "verify/usr/lib/omaspaces-chromium/$bin"
done
verify/usr/lib/omaspaces-chromium/chrome --version
mkdir -p "$OMA_BUILD_ROOT/packages"
sum=$(sha256sum "$package" | cut -d' ' -f1)
release="$OMA_BUILD_ROOT/packages/$sum"
mkdir -p "$release"
mv "$package" "$release/"
cd "$release"
sha256sum "$package" >SHA256SUMS
sha256sum -c SHA256SUMS
printf 'Verified package: %s/%s\n' "$release" "$package"
