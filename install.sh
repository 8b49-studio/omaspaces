#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
prefix=${PREFIX:-"$HOME/.local"}
[[ $prefix == /* ]] || prefix="$PWD/$prefix"
if [[ -e "$prefix/bin/omaspaces-panel" || -e "$HOME/.config/omarchy/plugins/omaspaces.browser" ]]; then
  echo "Retire the Chrome integration before replacing its controller." >&2
  exit 1
fi

files=(bin/omaspaces-cef bin/omaspaces share/applications/omaspaces.desktop
       share/licenses/omaspaces/{LICENSE,THIRD-PARTY-NOTICES})
previous="$prefix/share/omaspaces-previous"
case ${1:-install} in
  uninstall|--uninstall)
    for file in "${files[@]}"; do
      rm -f -- "$prefix/$file" "$previous/$file"
    done
    rmdir --ignore-fail-on-non-empty "$prefix/share/licenses/omaspaces" \
      "$previous"/{bin,share/applications,share/licenses/omaspaces,share/licenses,share} \
      "$previous" 2>/dev/null || true
    exit 0 ;;
  rollback|--rollback) source_dir=$previous ;;
  install) source_dir= ;;
  *) echo "Usage: ./install.sh [install|rollback|uninstall]" >&2; exit 2 ;;
esac

mkdir -p "$prefix"
work=$(mktemp -d "$prefix/.omaspaces.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
if [[ -z $source_dir ]]; then
  source_dir=$work/new
  packaging/stage.sh "$source_dir"
fi
for file in "${files[@]}"; do
  if [[ ! -s "$source_dir/$file" || -d "$prefix/$file" ]]; then
    echo "Cannot install $file from $source_dir" >&2
    exit 1
  fi
  mkdir -p "$prefix/${file%/*}"
done
if [[ $source_dir != "$previous" && -f "$prefix/bin/omaspaces-cef" ]]; then
  for file in "${files[@]}"; do
    (cd "$prefix" && cp -p --parents -- "$file" "$work")
  done
  for file in "${files[@]}"; do
    mkdir -p "$previous/${file%/*}"
    mv -fT "$work/$file" "$previous/$file"
  done
fi
for file in "${files[@]}"; do
  mv -fT "$source_dir/$file" "$prefix/$file"
done
