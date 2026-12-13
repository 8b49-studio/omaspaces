#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct)}
export SOURCE_DATE_EPOCH
export PKGDEST="$PWD/dist" BUILDDIR="$PWD/target/arch"
install -Dm644 packaging/PKGBUILD "$BUILDDIR/PKGBUILD"
mkdir -p "$PKGDEST"
cd "$BUILDDIR"
makepkg --cleanbuild --clean --force --nosign
