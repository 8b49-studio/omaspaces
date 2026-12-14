#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
root=${OMA_BUILD_ROOT:-"$HOME/Projects/omaspaces-chromium-build"}
export OMA_CHROMIUM_BIN=${1:-"$root/chromium-159.0.8154.58/out/Release/chrome"}
[[ $OMA_CHROMIUM_BIN == /* && -x $OMA_CHROMIUM_BIN ]]
if [[ -x $root/headless/usr/bin/sway ]]; then
  export PATH="$root/headless/usr/bin:$PATH"
  export LD_LIBRARY_PATH="$root/headless/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
fi
CHROMIUM_RESOURCES=1 tests/headless.sh
