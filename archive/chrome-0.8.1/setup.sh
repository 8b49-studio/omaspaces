#!/usr/bin/env bash
# Activate desktop integration only for the user who requested it.
set -euo pipefail
check=false
if [[ ${1:-} == --check ]]; then check=true; shift; fi
with_bar=false
case "$*" in
  "") ;;
  --with-bar) with_bar=true ;;
  -h|--help) echo "Usage: omaspaces-setup [--check] [--with-bar]"; exit 0 ;;
  *) echo "Usage: omaspaces-setup [--check] [--with-bar]" >&2; exit 2 ;;
esac
(( EUID != 0 )) || { echo "Run setup as your desktop user." >&2; exit 1; }
if [[ ${0##*/} == omaspaces-setup ]]; then
  prefix=$(cd "$(dirname "$0")/.." && pwd)
  cd "$prefix/share/omaspaces"
  if [[ ! $(type -P omaspaces) -ef "$prefix/bin/omaspaces" ||
        ! $(type -P omaspaces-panel) -ef "$prefix/bin/omaspaces-panel" ]]; then
    echo "Another OmaSpaces installation takes precedence. Check type -a omaspaces omaspaces-panel." >&2
    exit 1
  fi
else
  cd "$(dirname "$0")"
  prefix="$HOME/.local"
fi
conf="$HOME/.config/hypr"
config="$conf/hyprland.lua"
[[ -f $config ]] || { echo "Run setup in Omarchy with Lua Hyprland." >&2; exit 1; }
bindings=$(hyprctl -j binds)
if jq -e 'any(.[]; (.modmask==72 and
    (((.key|ascii_upcase)=="B" and .description!="OmaSpaces") or
     ((.key|ascii_upcase)=="R" and .description!="OmaSpaces: return to agent"))) or
    (.modmask==8 and (.key|ascii_upcase)=="S" and .description!="OmaSpaces: switch"))' <<<"$bindings" >/dev/null; then
  echo "Super + Alt + B, Super + Alt + R or Alt + S already in use" >&2
  exit 1
fi
if $with_bar; then
  ./bar.sh check
fi
if $check; then exit 0; fi
"$prefix/bin/omaspaces" summary >/dev/null
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp -p "$config" "$work/original"
if [[ -f $conf/omaspaces.lua ]]; then cp -p "$conf/omaspaces.lua" "$work/rule"; fi
install -m 644 hypr-omaspaces.lua "$conf/omaspaces.lua"
if ! grep -Fq 'hypr/omaspaces.lua' "$config"; then
  cat >> "$config" <<'LUA'

do local path = os.getenv("HOME") .. "/.config/hypr/omaspaces.lua"; local file = io.open(path, "r"); if file then file:close(); dofile(path) end end
LUA
fi
if ! hyprctl reload || [[ -n $(hyprctl configerrors) ]]; then
  hyprctl configerrors >&2
  cp -p "$work/original" "$config"
  if [[ -f $work/rule ]]; then cp -p "$work/rule" "$conf/omaspaces.lua"; else rm -f "$conf/omaspaces.lua"; fi
  hyprctl reload
  exit 1
fi
if $with_bar; then ./bar.sh install; fi
echo "Super + Alt + B opens the panel. Super + Alt + R hands back the active Space."
