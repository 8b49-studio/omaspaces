#!/usr/bin/env bash
# Build and verify local release files. Never contacts a publishing API.
set -euo pipefail
export LC_ALL=C.UTF-8
cd "$(dirname "$0")/.."
usage() { echo "Usage: packaging/release.sh [--repo OWNER/omaspaces]" >&2; }
owner=local
homepage=https://omaspaces.invalid
release=
if [[ $# -eq 2 && $1 == --repo && $2 =~ ^([A-Za-z0-9][A-Za-z0-9-]{0,38})/omaspaces$ ]]; then
  owner=${BASH_REMATCH[1]}
  homepage=https://github.com/$2
  release='$url/releases/download/v$pkgver/'
elif [[ $# -ne 0 ]]; then
  usage
  exit 2
fi
[[ -z $(git status --porcelain) ]] || { echo "Commit or set aside local changes first." >&2; exit 1; }
rev=$(git rev-parse --verify HEAD)
SOURCE_DATE_EPOCH=$(git show -s --format=%ct "$rev")
export SOURCE_DATE_EPOCH
version=$(sed -n 's/^version = "\([0-9.]*\)"/\1/p' Cargo.toml)
read -r cairn hash < cairn.lock
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && $cairn =~ ^[a-f0-9]{40}$ && $hash =~ ^[a-f0-9]{64}$ ]]
[[ $(uname -m) == x86_64 ]] || { echo "Build on x86_64 Arch Linux." >&2; exit 1; }
destination="$PWD/dist/$owner/$version"
[[ ! -e $destination ]] || { echo "Move the existing output aside first: $destination" >&2; exit 1; }
mkdir -p "dist/$owner"
work=$(mktemp -d "$PWD/dist/.release.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
output="$work/release"
mkdir -p "$output"/{assets,aur,packages} "$work"/{sources,build}
export SRCDEST="$work/sources" PKGDEST="$output/packages" BUILDDIR="$work/build"
export CMAKE_BUILD_PARALLEL_LEVEL=${CMAKE_BUILD_PARALLEL_LEVEL:-4}
# Preserve Arch's tools even if the desktop has Node or Cargo shims.
export PATH="/usr/bin:$PATH"
source_name="omaspaces-$version.tar.gz"
binary_name="omaspaces-$version-x86_64.tar.gz"
git archive --prefix="omaspaces-$version/" "$rev" | gzip -n > "$output/assets/$source_name"
printf '%s\n' "$rev" > "$output/COMMIT"

build_package() (
  name=$1
  archive=$2
  recipe="$output/aur/$name"
  mkdir "$recipe"
  cp "$output/assets/$archive" "$SRCDEST/"
  checksum=$(sha256sum "$SRCDEST/$archive" | cut -d' ' -f1)
  sed -n '/^depends=(/,/^makedepends=/{ /^makedepends=/!p; }' packaging/aur/PKGBUILD.in > "$work/deps"
  sed -e "s|@VERSION@|$version|g" -e "s|@URL@|url='$homepage'|g" \
      -e "s|@RELEASE@|$release|g" -e "s|@SOURCE_SHA@|$checksum|g" \
      -e "s|@CAIRN@|$cairn|g" -e "s|@CAIRN_SHA@|$hash|g" \
      -e "/^@DEPENDENCIES@$/r $work/deps" -e '/^@DEPENDENCIES@$/d' \
      "packaging/aur/PKGBUILD${name#omaspaces}.in" > "$recipe/PKGBUILD"
  cd "$recipe"
  makepkg --printsrcinfo > .SRCINFO
  makepkg --cleanbuild --clean --nocolor --nosign --check
)
build_package omaspaces "$source_name"
mkdir "$work/stage"
bsdtar -xf "$PKGDEST/omaspaces-$version-"*-x86_64.pkg.tar.zst -C "$work/stage" usr
tar -C "$work/stage" --sort=name --mtime="@$SOURCE_DATE_EPOCH" --owner=0 --group=0 \
    --numeric-owner -cf - usr | gzip -n > "$output/assets/$binary_name"
build_package omaspaces-bin "$binary_name"
(cd "$output/assets" && sha256sum ./*.tar.gz > SHA256SUMS)
packaging/verify.sh "$output"
mv -T "$output" "$destination"
echo "Verified release files in $destination"
