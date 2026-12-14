#!/usr/bin/env bash
# Launch a compositor with only a virtual output and disposable browser data.
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
export XDG_RUNTIME_DIR="$tmp" XDG_DATA_HOME="$tmp/data" XDG_CACHE_HOME="$tmp/cache"
export OMASPACES_PROFILE=integration
unset DISPLAY WAYLAND_DISPLAY SWAYSOCK HYPRLAND_INSTANCE_SIGNATURE
printf '%s\n' 'output HEADLESS-1 mode 1600x1000' 'default_border none' 'focus_follows_mouse no' 'seat seat0 fallback true' > "$tmp/config"
WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 \
  sway --unsupported-gpu -c "$tmp/config" >"$tmp/compositor.log" 2>&1 &
compositor=$!
cleanup() {
  if [[ -n ${browser:-} ]]; then
    swaymsg -q "[pid=$browser] kill" || true
    wait "$browser" || true
  fi
  kill "$compositor" 2>/dev/null || true
  wait "$compositor" || true
  rm -rf "$tmp"
}
trap cleanup EXIT
for i in {1..100}; do
  [[ -S "$tmp/wayland-1" && -S "$tmp/sway-ipc.$UID.$compositor.sock" ]] && break
  sleep .05
done
export SWAYSOCK="$tmp/sway-ipc.$UID.$compositor.sock" WAYLAND_DISPLAY=wayland-1
[[ -S $SWAYSOCK && -S $tmp/$WAYLAND_DISPLAY ]] || { cat "$tmp/compositor.log"; exit 1; }
if [[ ${OMA_LAZY_TEST:-0} == 1 ]]; then
  "${OMA_METRICS_PYTHON:-/usr/bin/python3}" tests/chromium_lazy.py
  exit 0
fi
if [[ ${CHROMIUM_RESOURCES:-0} == 1 ]]; then
  "${OMA_METRICS_PYTHON:-/usr/bin/python3}" tests/chromium_resources.py
  exit 0
fi
if [[ ${CHROMIUM_PROBE:-0} == 1 ]]; then
  if [[ ${OMA_CHECK_LAUNCHER:-0} == 1 ]]; then python3 tests/chromium_window.py; fi
  python3 tests/chromium_probe.py
  exit 0
fi
bin=${OMASPACES_BIN:-target/release/omaspaces}
"$bin" &
browser=$!
for i in {1..100}; do
  [[ -S $tmp/omaspaces-integration.sock ]] && break
  sleep .05
done
sleep .4
if [[ ${RESOURCES:-0} == 1 ]]; then
  "${OMA_METRICS_PYTHON:-/usr/bin/python3}" tests/resources.py "$browser"
  exit 0
fi
python3 tests/profiles.py
sleep .3
"$bin" nodejs < tests/control.mjs
python3 tests/switch.py
