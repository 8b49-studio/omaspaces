#!/usr/bin/env bash
# Build the OmaSpaces downstream using a pinned Arch Linux toolchain recipe.
set -eo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=${OMA_BUILD_ROOT:-"$HOME/Projects/omaspaces-chromium-build"}
mkdir -p "$root"
cd "$root"
exec 9>.build.lock
flock -n 9 || exit 1
export PATH=/usr/bin:/bin
export LC_ALL=C.UTF-8
export CARCH=x86_64
export srcdir="$root"
arch_rev=e76b496ed0dc97d50c952353b55c8564a0617ac1
checkout() {
  if [[ ! -d $1/.git ]]; then
    git init -q "$1"
    git -C "$1" fetch --depth=1 "$2" "$3"
    git -C "$1" checkout --detach FETCH_HEAD
  fi
  [[ $(git -C "$1" rev-parse HEAD) == "$3" ]]
}
checkout arch https://gitlab.archlinux.org/archlinux/packaging/packages/chromium.git "$arch_rev"
git -C arch diff --quiet HEAD -- .
# Exclude Arch-only credentials and the distribution launcher. Supply our
# own target list and keep the Ninja database across incremental builds.
sed -e '/google_api_key/d' -e '/make -C chromium-launcher/d' \
    -e '/use-oauth2-client-switches-as-default.patch$/d' \
    -e '/^  ninja -C out\/Release /d' arch/PKGBUILD >recipe.bash
source ./recipe.bash
pacman -T "${makedepends[@]}" "${depends[@]}"
checkout crubit https://github.com/google/crubit.git "$_crubit_rev"
file=${source[0]##*/}
if [[ ! -f $file ]]; then
  curl -fsSL --retry 3 -C - -o "$file.part" "${source[0]}"
  mv "$file.part" "$file"
fi
tree=chromium-$pkgver
if [[ ! -f $tree/.prepared ]]; then
  echo "${sha256sums[0]}  $file" | sha256sum -c -
  if [[ ! -d $tree ]]; then tar -xf "$file"; fi
  for patchfile in arch/*.patch; do ln -sf "$patchfile" .; done
  (prepare)
  touch "$tree/.prepared"
fi
python3 "$here/apply.py" "$tree"
export CC=clang CXX=clang++ AR=ar NM=nm RUSTC_BOOTSTRAP=1
export CFLAGS='-Wno-unknown-warning-option -Wno-builtin-macro-redefined'
export CXXFLAGS="$CFLAGS"
export CPPFLAGS='-D__DATE__= -D__TIME__= -D__TIMESTAMP__='
export LDFLAGS='-Wl,-z,relro -Wl,-z,now'
# GN reads the recipe's amended flags again when Ninja regenerates its graph.
# Keep both invocations in the same shell so completed objects stay reusable.
build
cd "$root"
cargo build --manifest-path "$here/Cargo.toml" --locked --release
install -m755 "$here/target/release/omaspaces-chromium" "$tree/out/Release/"
exec ninja -C "$tree/out/Release" -j"${OMA_JOBS:-7}" -l"${OMA_LOAD:-13}" chrome chrome_sandbox
