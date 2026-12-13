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
command -v pkg-config >/dev/null || { echo "Install pkg-config before installing OmaSpaces." >&2; exit 1; }
pkg-config --exists libsecret-1 || { echo "Install libsecret with its headers before installing OmaSpaces." >&2; exit 1; }
command -v cc >/dev/null || { echo "Install a C compiler before installing OmaSpaces." >&2; exit 1; }
./setup.sh --check "$@"
if $with_bar; then
  node --test plugin/tests/*.cjs
fi
mkdir -p "$prefix/share" "$prefix/bin"
work=$(mktemp -d "$prefix/share/.omaspaces-install.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
cargo test --locked
# The keyring helper and its link-time wrapped test follow T3 Code's build flags.
read -ra secret_flags < <(pkg-config --cflags --libs libsecret-1)
cc -std=c11 -O2 -Wall -Wextra -Werror browser-secret.c -o "$work/omaspaces-browser-secret" "${secret_flags[@]}"
cc -std=c11 -O2 -Wall -Wextra -Werror tests/browser-secret_test.c -o "$work/browser-secret-test" \
  -Wl,--wrap=secret_service_search_sync -Wl,--wrap=secret_item_get_locked -Wl,--wrap=secret_item_get_secret \
  "${secret_flags[@]}"
"$work/browser-secret-test"
/usr/bin/python3 -I -B tests/test_profile_import.py
cargo build --release --locked
cmake -S panel -B "$work/ui" -DCMAKE_BUILD_TYPE=Release
cmake --build "$work/ui" --parallel 4
ctest --test-dir "$work/ui" --output-on-failure
mkdir -p "$work/runtime/bin"
./build-runtime.sh "$work/runtime"
ln -s "$prefix/bin/omaspaces" "$work/runtime/bin/ego-browser"
install -m 644 profile-import.py "$work/runtime/profile-import.py"
install -m 755 "$work/omaspaces-browser-secret" "$work/runtime/omaspaces-browser-secret"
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
/usr/bin/pkaction --action-id org.omaspaces.import-session >/dev/null
install -m 755 target/release/omaspaces "$prefix/bin/omaspaces.new"
cmake --install "$work/ui" --prefix "$prefix"
if $live; then
  # The helper goes first: the new importer must never run without it.
  mv -fT "$work/runtime/omaspaces-browser-secret" "$runtime/omaspaces-browser-secret"
  mv -fT "$work/runtime/profile-import.py" "$runtime/profile-import.py"
else
  if [[ -e $runtime ]]; then mv "$runtime" "$work/old"; fi
  mv "$work/runtime" "$runtime" || { if [[ -d $work/old ]]; then mv "$work/old" "$runtime"; fi; exit 1; }
fi
mv "$prefix/bin/omaspaces.new" "$prefix/bin/omaspaces"
desktop-file-validate "$prefix/share/applications/omaspaces-panel.desktop"
./setup.sh "$@"
