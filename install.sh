#!/usr/bin/env bash
# Install OmaSpaces for the current desktop user.
set -euo pipefail
cd "$(dirname "$0")"
with_bar=false
case "$*" in
  "") ;;
  --with-bar) with_bar=true ;;
  *) echo "Usage: $0 [--with-bar]" >&2; exit 2 ;;
esac
prefix="$HOME/.local"
runtime="$prefix/share/omaspaces"
conf="$HOME/.config/hypr"
config="$conf/hyprland.lua"
state=${XDG_STATE_HOME:-$HOME/.local/state}/omaspaces
[[ -x /usr/bin/google-chrome-stable && -f $config ]] || { echo "Google Chrome and Omarchy are required" >&2; exit 1; }
for tool in /usr/bin/python3 /usr/bin/pkcheck /usr/bin/pkaction; do
  [[ -x $tool ]] || { echo "Install Python and polkit before installing OmaSpaces." >&2; exit 1; }
done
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
  node --test plugin/tests/*.cjs
fi
mkdir -p "$prefix/share" "$prefix/bin"
work=$(mktemp -d "$prefix/share/.omaspaces-install.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
cargo test --locked
/usr/bin/python3 -I -B tests/test_profile_import.py
cargo build --release --locked
cmake -S panel -B "$work/ui" -DCMAKE_BUILD_TYPE=Release
cmake --build "$work/ui" --parallel 4
ctest --test-dir "$work/ui" --output-on-failure
mkdir -p "$work/runtime/bin"
./build-runtime.sh "$work/runtime"
ln -s "$prefix/bin/omaspaces" "$work/runtime/bin/ego-browser"
install -m 644 profile-import.py "$work/runtime/profile-import.py"
if [[ -e $runtime && ! -f $runtime/UPSTREAM ]]; then
  echo "Unknown previous runtime" >&2
  exit 1
fi
# Leave the running host, its open windows and its JS files in place for UI updates.
live=false
if [[ -S $state/host/host.sock ]]; then
  if ! cmp -s "$work/runtime/UPSTREAM" "$runtime/UPSTREAM" ||
     ! diff -qr "$work/runtime/out" "$runtime/out" >/dev/null; then
    echo "The browser runtime changed. Finish your Spaces and stop this host before updating." >&2
    exit 1
  fi
  live=true
fi
policy=org.omaspaces.import-data.policy
if ! cmp -s "$policy" "/usr/share/polkit-1/actions/$policy"; then
  echo "Installing the polkit action for user confirmation of browser imports."
  sudo /usr/bin/install -o root -g root -m 0644 "$policy" "/usr/share/polkit-1/actions/$policy"
fi
/usr/bin/pkaction --action-id org.omaspaces.import-data >/dev/null
install -m 755 target/release/omaspaces "$prefix/bin/omaspaces.new"
cmake --install "$work/ui" --prefix "$prefix"
if $live; then
  mv -fT "$work/runtime/profile-import.py" "$runtime/profile-import.py"
else
  if [[ -e $runtime ]]; then mv "$runtime" "$work/old"; fi
  mv "$work/runtime" "$runtime" || { if [[ -d $work/old ]]; then mv "$work/old" "$runtime"; fi; exit 1; }
fi
mv "$prefix/bin/omaspaces.new" "$prefix/bin/omaspaces"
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
desktop-file-validate "$prefix/share/applications/omaspaces-panel.desktop"
"$prefix/bin/omaspaces" summary >/dev/null
if $with_bar; then ./bar.sh install; fi
echo "OmaSpaces installed. Super + Alt + B opens the panel. Super + Alt + R hands back the active Space."
