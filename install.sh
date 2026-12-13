#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
prefix=${PREFIX:-"$HOME/.local"}
if [[ -e "$prefix/bin/omaspaces-panel" || -e "$HOME/.config/omarchy/plugins/omaspaces.browser" ]]; then
  echo "Retire the Chrome integration before replacing its controller." >&2
  exit 1
fi
cargo build --locked --release
desktop-file-validate omaspaces.desktop
install -Dm755 target/release/omaspaces "$prefix/bin/omaspaces.new"
mv -T "$prefix/bin/omaspaces.new" "$prefix/bin/omaspaces"
install -Dm644 omaspaces.desktop "$prefix/share/applications/omaspaces.desktop"
