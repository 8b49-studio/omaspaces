#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")"
source env.sh
PROBE_ROOT=$(mktemp -d)
export PROBE_ROOT
trap 'rm -rf -- "$PROBE_ROOT"' EXIT
target/debug/omaspaces-cef-probe --ozone-platform=wayland
