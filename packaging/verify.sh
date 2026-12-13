#!/usr/bin/env bash
# Exercise each archive with a clean home. No installation or active browser needed.
set -euo pipefail
output=$(cd "$1" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
(cd "$output/assets" && sha256sum -c SHA256SUMS)
for name in omaspaces omaspaces-bin; do
  recipe="$output/aur/$name"
  (cd "$recipe" && makepkg --printsrcinfo | cmp .SRCINFO -)
  version=$(awk '$1 == "pkgver" {print $3}' "$recipe/.SRCINFO")
  packages=("$output/packages/$name-$version-"*-x86_64.pkg.tar.zst)
  [[ ${#packages[@]} == 1 && -f ${packages[0]} ]]
  package=${packages[0]}
  [[ $(pacman -Qqp "$package") == "$name" ]]
  root="$work/$name"
  mkdir "$root"
  bsdtar -xf "$package" -C "$root"
  [[ -d $root/usr && ! -e $root/etc && ! -e $root/home ]]
  if grep -aFq -- "${CARGO_HOME:-$HOME/.cargo}/registry/" "$root/usr/bin/omaspaces"; then
    echo "$name embeds a local Cargo registry path." >&2
    exit 1
  fi
  for notice in LICENSE LICENSE.cairn LICENSE.t3code NOTICE.cairn LICENSE.acorn; do
    test -s "$root/usr/share/licenses/$name/$notice"
  done
  test -s "$root/usr/share/polkit-1/actions/org.omaspaces.import-data.policy"
  test -s "$root/usr/share/omaspaces/skills/omaspaces/SKILL.md"
  test -s "$root/usr/share/omaspaces/plugin/manifest.json"
  test -x "$root/usr/lib/omaspaces/omaspaces-browser-secret"
  grep -q 'action id="org.omaspaces.import-session"' "$root/usr/share/polkit-1/actions/org.omaspaces.import-data.policy"
  desktop-file-validate "$root/usr/share/applications/omaspaces-panel.desktop"
  (
    export HOME="$work/home-$name" PATH="$root/usr/bin:/usr/bin"
    export XDG_RUNTIME_DIR="$HOME/run" XDG_STATE_HOME="$HOME/state" XDG_CONFIG_HOME="$HOME/.config"
    unset OMASPACES_HOME OMASPACES_RUNTIME OMASPACES_SESSION OMASPACES_CLI HYPRLAND_INSTANCE_SIGNATURE
    mkdir -pm700 "$XDG_RUNTIME_DIR"
    [[ $(omaspaces --version) == "OmaSpaces $version" ]]
    omaspaces-setup --help
    omaspaces list | jq -e '(.spaces == [] and .profiles == [])'
    omaspaces import-sources | jq -e '. == []'
    helper="$root/usr/lib/omaspaces/omaspaces-browser-secret"
    status=0; "$helper" unsupported-browser || status=$?
    [[ $status == 64 ]]  # Refused before the keyring is asked.
    omaspaces profile Example >/dev/null
    omaspaces list | jq -e '.defaultProfile == "example"'
    [[ $(omaspaces run which ego-browser) -ef $root/usr/bin/omaspaces ]]
    omaspaces run ego-browser --version
    QT_QPA_PLATFORM=offscreen OMARCHY_LOOK_SCREENSHOT="$HOME/settings.png" \
        timeout 12 omaspaces-panel --settings
    test -s "$HOME/settings.png"
  )
  if command -v namcap >/dev/null; then
    namcap "$recipe/PKGBUILD" "$package" | tee "$work/$name.log"
    if grep -q ' E: ' "$work/$name.log"; then exit 1; fi
  fi
done
diff -qr --exclude=licenses "$work/omaspaces/usr" "$work/omaspaces-bin/usr"
diff -qr "$work/omaspaces/usr/share/licenses/omaspaces" "$work/omaspaces-bin/usr/share/licenses/omaspaces-bin"
