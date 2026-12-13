# Arch preview packages

Use an x86_64 Arch checkout with base-devel, Cargo, Python, desktop-file-utils
and system cef 158.0.7. Close OmaSpaces before changing versions. Choose one
installation method so a local executable cannot shadow the system launcher.
Neither method sets a default browser or migrates profiles.

## User installation

Run `./install.sh` from the repository root to install or upgrade. Put
`~/.local/bin` on your desktop session's PATH. For a custom prefix, pass the
same absolute `PREFIX` on every invocation and include its bin directory on PATH.
Run `./install.sh rollback` to restore the previous complete CEF installation
once. Run `./install.sh uninstall` to remove both versions.

## Local pacman package

Run `packaging/arch.sh` as a regular user. The local PKGBUILD builds from the
current checkout. Keep the resulting package in dist and increment the release
for an upgrade, for example `OMASPACES_PKGREL=2 packaging/arch.sh`.
Rebuilding the same release replaces its archive.

```sh
sudo pacman -U dist/omaspaces-0.10.0_dev-1-x86_64.pkg.tar.zst
sudo pacman -U dist/omaspaces-0.10.0_dev-2-x86_64.pkg.tar.zst
sudo pacman -U dist/omaspaces-0.10.0_dev-1-x86_64.pkg.tar.zst
sudo pacman -R omaspaces
```

For a repeat build, run from the same clean revision and absolute path with
the same toolchain, installed packages and makepkg configuration. The script
defaults SOURCE_DATE_EPOCH to the commit timestamp. Compare SHA-256 sums
before and after rebuilding. Arch records build paths in .BUILDINFO.

Run `packaging/test.sh` for temporary user installs and two real makepkg runs
with mock executables. It never installs a system package. For acceptance on
a disposable Arch host, repeat the commands above with real builds. Check
`xdg-settings get default-web-browser` and a closed test profile before and
after each step. Launch with `OMASPACES_PROFILE=demo omaspaces` to check the
installed engine. A rollback restores program files only.

The installed share/licenses/omaspaces directory contains the project license
and THIRD-PARTY-NOTICES. Review the generated crate inventory and available
license texts against the final lockfile before distribution. The system cef
package supplies the CEF and Chromium license files.
