#!/bin/bash
set -euo pipefail
# Check the host dependencies, then run pacman in a disposable, offline root.
out=$(cd "$1" && pwd)
for name in omaspaces omaspaces-bin; do
  bins=("$out/packages/$name-"[0-9]*-x86_64.pkg.tar.zst)
  [[ ${#bins[@]} -eq 1 && -f ${bins[0]} ]]
  mapfile -t deps < <(awk '$1 == "depends" {print $3}' "$out/aur/$name/.SRCINFO")
  pacman -T "${deps[@]}"
  bwrap --ro-bind /usr /usr --symlink usr/lib /lib --symlink usr/lib /lib64 \
    --symlink usr/bin /bin --proc /proc --dev /dev --tmpfs /tmp \
    --unshare-all --uid 0 --gid 0 --die-with-parent --clearenv --setenv PATH /usr/bin \
    --ro-bind "${bins[0]}" /test.pkg.tar.zst -- /usr/bin/bash -euc '
      mkdir -p /tmp/root/var/lib/pacman /tmp/root/var/cache/pacman/pkg
      printf "[options]\nArchitecture = auto\nLocalFileSigLevel = Optional\n" >/tmp/pacman.conf
      manager=(pacman --root /tmp/root --cachedir /tmp/root/var/cache/pacman/pkg --config /tmp/pacman.conf --noconfirm)
      "${manager[@]}" -Udd /test.pkg.tar.zst
      "${manager[@]}" -Qk "$1"
      test -x /tmp/root/usr/bin/omaspaces-setup
      test -x /tmp/root/usr/lib/omaspaces/bin/ego-browser
      test -x /tmp/root/usr/lib/omaspaces/omaspaces-browser-secret
      "${manager[@]}" -R "$1"
      test ! -f /tmp/root/usr/bin/omaspaces
      test ! -e /tmp/root/usr/lib/omaspaces
      test ! -e /tmp/root/usr/share/omaspaces
      test ! -e /tmp/root/usr/share/polkit-1/actions/org.omaspaces.import-data.policy
    ' bash "$name"
done
