#!/usr/bin/env bash
# Keep the plugin optional. Only manage this installer's unchanged files.
set -euo pipefail
cd "$(dirname "$0")"
id=omaspaces.browser
shell="$HOME/.config/omarchy"
target="$shell/plugins/$id"
mode=${1:-install}

fingerprint() (
  cd "$1"
  find . -type f ! -name .omaspaces-managed -print0 | LC_ALL=C sort -z | xargs -0 sha256sum
)
if [[ -e $target || -L $target ]]; then
  if [[ -L $target || ! -f $target/.omaspaces-managed ]] ||
     [[ -n $(find "$target" ! -type f ! -type d -print -quit) ]] ||
     ! fingerprint "$target" | cmp -s - "$target/.omaspaces-managed"; then
    echo "Keeping an unmanaged or locally modified widget at $target" >&2
    exit 1
  fi
fi
if [[ $mode == remove ]]; then
  if [[ -d $target ]]; then
    omarchy plugin disable "$id"
    rm -r -- "$target"
    omarchy-shell shell rescanPlugins
  fi
  exit 0
fi
[[ $mode == check || $mode == install ]] || { echo "Usage: $0 [check|install|remove]" >&2; exit 2; }
omarchy plugin validate "$PWD/plugin"
omarchy plugin list --json | jq -e 'type == "array"' >/dev/null
[[ $mode == install ]] || exit 0
mkdir -p "$shell/plugins"
work=$(mktemp -d "$shell/.omaspaces-bar.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
mkdir "$work/new"
cp -R plugin/{manifest.json,BarWidget.qml,Overview.qml,Gallery.qml,SpaceTile.qml,Model.js,i18n} "$work/new"
fingerprint "$work/new" > "$work/new/.omaspaces-managed"
omarchy plugin validate "$work/new"
if [[ -f $shell/shell.json ]]; then cp -p "$shell/shell.json" "$work/config"; fi
placement=(--section right)
if [[ -f $work/config ]] && jq -e 'any(.bar.layout.right[]?; .id == "omarchy.agents")' "$work/config" >/dev/null; then
  placement=(--after omarchy.agents)
fi

rollback() {
  trap - ERR
  if [[ ! -d $work/new ]]; then mv "$target" "$work/new"; fi
  if [[ -d $work/previous ]]; then mv "$work/previous" "$target"; fi
  if [[ -f $work/config ]]; then cp -p "$work/config" "$shell/shell.json"; fi
  omarchy-shell shell rescanPlugins || true
  exit 1
}
if [[ -d $target ]]; then mv "$target" "$work/previous"; fi
trap rollback ERR
mv "$work/new" "$target"
omarchy-shell shell rescanPlugins
enabled() {
  omarchy plugin list --json | jq -e --arg id "$id" 'any(.[]; .id == $id and .enabled)' >/dev/null
}
if ! enabled; then omarchy plugin enable "$id" "${placement[@]}"; fi
enabled
trap - ERR
# A rescan alone can leave Quickshell using the previous QML components.
if [[ -d $work/previous ]] && ! cmp -s "$work/previous/.omaspaces-managed" "$target/.omaspaces-managed"; then
  omarchy restart shell
fi
