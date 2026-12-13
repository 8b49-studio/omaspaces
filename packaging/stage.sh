#!/usr/bin/env bash
set -euo pipefail
out=${1:?expected staging prefix}
pacman -T 'cef=158.0.7'
test -s /usr/share/licenses/cef/LICENSE-CEF
test -s /usr/share/licenses/cef/LICENSE-CHROMIUM
desktop-file-validate omaspaces.desktop
export CARGO_TARGET_DIR="$PWD/target"
cargo build --locked --release
install -Dm755 -t "$out/bin" target/release/{omaspaces,omaspaces-cef}
install -Dm644 omaspaces.desktop "$out/share/applications/omaspaces.desktop"
licenses="$out/share/licenses/omaspaces"
install -Dm644 LICENSE "$licenses/LICENSE"
python3 packaging/notices.py > "$licenses/THIRD-PARTY-NOTICES"
