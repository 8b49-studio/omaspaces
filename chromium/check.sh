#!/usr/bin/env bash
# Run only disposable profiles on a private compositor. Never use a desktop.
set -euo pipefail
cd "$(dirname "$0")/.."
root=${OMA_BUILD_ROOT:-"$HOME/Projects/omaspaces-chromium-build"}
export OMA_CHROMIUM_BIN=${1:-"$root/chromium-159.0.8154.58/out/Release/chrome"}
[[ $OMA_CHROMIUM_BIN == /* && -x $OMA_CHROMIUM_BIN ]] || {
    echo "Missing browser executable: $OMA_CHROMIUM_BIN" >&2
    exit 1
}
if [[ $# == 0 ]]; then export OMA_CHECK_LAUNCHER=1; fi
unset DISPLAY WAYLAND_DISPLAY SWAYSOCK HYPRLAND_INSTANCE_SIGNATURE
"$OMA_CHROMIUM_BIN" --version
sha256sum "$OMA_CHROMIUM_BIN"
cargo build --release --locked --example chromium_probe
cargo build --manifest-path chromium/Cargo.toml --release --locked
if [[ $# == 0 ]]; then
  install -m755 chromium/choose-profile.py "$(dirname "$OMA_CHROMIUM_BIN")/choose-profile.py"
  install -m755 chromium/target/release/omaspaces-chromium "$(dirname "$OMA_CHROMIUM_BIN")/omaspaces-chromium"
fi
timeout 30 python3 tests/chromium_start.py
timeout 30 python3 tests/chromium_settings.py
python3 tests/chromium_transfer.py
python3 tests/chromium_sessions.py
if [[ ${OMA_PICKER_TEST:-0} == 1 ]]; then
  node chromium/check-settings.mjs
  CHROMIUM="$OMA_CHROMIUM_BIN" timeout 35 node tests/chromium_extension_picker.mjs
  timeout 35 node tests/chromium_migration.mjs
  CHROMIUM="$OMA_CHROMIUM_BIN" timeout 35 node tests/chromium_preference_picker.mjs
  timeout 40 node tests/chromium_preferences_ui.mjs
fi
timeout 30 python3 tests/chromium_history.py
python3 tests/chromium_extensions.py
timeout 30 python3 tests/chromium_reinstall.py
python3 tests/chromium_choose.py
timeout 65 python3 tests/chromium_chooser.py
timeout 90 python3 tests/chromium_preferences.py
python3 tests/chromium_dev.py
timeout 35 python3 tests/chromium_reload.py
if [[ -x $root/headless/usr/bin/sway ]]; then
  export PATH="$root/headless/usr/bin:$PATH"
  export LD_LIBRARY_PATH="$root/headless/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
fi
OMA_JS_AGENT=1 OMA_RESUME=1 OMA_READ_ROUNDS=100 OMA_HANDOFF_ROUNDS=100 OMA_CROSS_PATH=1 CHROMIUM_PROBE=1 ROUNDS=${ROUNDS:-3} tests/headless.sh
if [[ ${OMA_PACKAGE_AFTER_CHECK:-0} == 1 && $# == 0 ]]; then
  chromium/package-local.sh
  chromium/resources.sh >"$root/tabs-downstream.jsonl"
fi
