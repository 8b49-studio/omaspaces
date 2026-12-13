#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
export HOME="$tmp/home" PREFIX="$tmp/home/.local" SOURCE_DATE_EPOCH=1770000000
export PATH="$tmp:$PATH"
mkdir -p "$HOME/.config" "$PREFIX/share/omaspaces/profiles/demo"
printf 'other.desktop\n' > "$HOME/.config/mimeapps.list"
printf 'keep\n' > "$PREFIX/share/omaspaces/profiles/demo/data"
cp -r packaging install.sh omaspaces.desktop LICENSE "$tmp/"
cd "$tmp"
cat > cargo <<'MOCK'
#!/usr/bin/env bash
set -eu
if [[ $1 == metadata ]]; then
  echo '{"packages":[]}'
  exit
fi
[[ $* == 'build --locked --release' ]]
mkdir -p target/release
for name in omaspaces omaspaces-cef; do
  printf '#!/bin/sh\necho %s-%s\n' "$name" "$VERSION" > "target/release/$name"
done
if [[ $VERSION == incomplete ]]; then rm target/release/omaspaces-cef; fi
MOCK
chmod +x cargo
verify_pair() {
  for name in omaspaces omaspaces-cef; do
    [[ $("$PREFIX/bin/$name") == "$name-$1" ]]
  done
  cmp omaspaces.desktop "$PREFIX/share/applications/omaspaces.desktop"
  grep -q LICENSE-CHROMIUM "$PREFIX/share/licenses/omaspaces/THIRD-PARTY-NOTICES"
}
VERSION=one ./install.sh
verify_pair one
if VERSION=incomplete ./install.sh 2>/dev/null; then exit 1; fi
verify_pair one
VERSION=two ./install.sh
verify_pair two
./install.sh rollback
verify_pair one
./install.sh uninstall
[[ ! -e $PREFIX/bin/omaspaces && ! -e $PREFIX/bin/omaspaces-cef ]]
[[ ! -e $PREFIX/share/applications/omaspaces.desktop ]]
grep -qx keep "$PREFIX/share/omaspaces/profiles/demo/data"
grep -qx other.desktop "$HOME/.config/mimeapps.list"

export VERSION=arch
packaging/arch.sh
pkg=(dist/*.pkg.tar.zst)
cp "${pkg[0]}" first.pkg
packaging/arch.sh
cmp first.pkg "${pkg[0]}"
pacman -Qp first.pkg
mkdir extract
bsdtar -xf first.pkg -C extract
PREFIX="$tmp/extract/usr" verify_pair arch
echo 'Mock installation and repeat package checks passed.'
