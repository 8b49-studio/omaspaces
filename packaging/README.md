# Arch packages for OmaSpaces

Build on x86_64 Arch Linux as an ordinary user. Running the desktop integration requires Omarchy with Lua Hyprland. Google Chrome Stable is a separate dependency. Neither package includes a browser or user data.

## Local build

Install `base-devel`, Git, `namcap`, `bubblewrap` and the dependencies in [PKGBUILD.in](aur/PKGBUILD.in) including the build and check dependencies. Use a clean checkout. The build downloads Cairn at the revision and checksum in `cairn.lock` and fetches the locked npm and Cargo dependencies.

```bash
./packaging/release.sh
out=dist/local/0.8.1
./packaging/verify.sh "$out"
./packaging/test-pacman.sh "$out"
```

The release script archives the current commit, builds `omaspaces` from source, packages its installed files as `omaspaces-bin` and runs the verifier. The verifier checks the metadata, licenses, checksums and desktop entry. It runs the CLI and Qt settings window with temporary home directories and compares both packages. The last command checks installed dependencies with `pacman -T`, then tests installation and removal in disposable offline roots. This does not cover conflicts with files on your desktop.

`COMMIT` records the source revision. `packages/` contains installable package files. `assets/` contains the two release archives and `SHA256SUMS`. The two directories in `aur/` contain generated recipes and metadata. Local recipes use `omaspaces.invalid` and expect the local archives in `SRCDEST`. **Keep local recipes out of the AUR.** The script refuses to overwrite an existing output directory.

To install a trusted local build, choose one variant. This example installs the source build.

```bash
sudo pacman -U "$out/packages/omaspaces-0.8.1-1-x86_64.pkg.tar.zst"
omaspaces-setup --check --with-bar
omaspaces-setup --with-bar
```

Run both setup commands as your desktop user. To remove the managed widget before uninstalling, run `/usr/share/omaspaces/bar.sh remove`. The package manager leaves your Hyprland configuration and profile data in place.

## Switching from install.sh

1. Finish work in all Spaces and close the picker. `omaspaces stop` closes every Space, including kept tabs. Leave profile data and the state directory intact.
2. Check `type -a omaspaces omaspaces-panel`. Retire the earlier local executables and desktop overrides so that both commands resolve to `/usr/bin` after installation.
3. Check `pacman -Qo /usr/share/polkit-1/actions/org.omaspaces.import-data.policy` if the action file exists. A manual installation may have placed an unowned copy there. Compare it with the trusted source file using `cmp`. Only for an identical unowned copy, add `--overwrite usr/share/polkit-1/actions/org.omaspaces.import-data.policy` to this installation's `pacman -U` command. Investigate any different file or other owner before proceeding.
4. Install one package, verify the executable paths and rerun setup.

## Updating from the development tree

The source comes from `apps/omaspaces` in the homelab repository. Its `export-source.sh` lists the files that belong to this tree and writes the English README as `README.md`.

1. Export the new version. Note the homelab commit that carries the version this tree holds now.
2. Replace each exported file that this tree did not adapt. Keep the release-specific `build-runtime.sh`, `cairn.lock`, `setup.sh`, `preview.png` and `.gitignore`.
3. Merge the adapted files three-way with `git merge-file THIS BASE NEW`, where THIS is the file in this tree, BASE the previous version from the noted homelab commit and NEW the export: `install.sh` delegates the desktop setup to `setup.sh`, `panel/CMakeLists.txt` uses the license directory `omaspaces`, and `src/main.rs` adds `default_runtime`. Merge `README.md` the same way to keep the package sections, and `panel/tests/import_tests.cpp` to keep its waits.
4. Set the version in `plugin/manifest.json`. Run `cargo test --locked`, the two `cc` lines and `tests/test_profile_import.py` from `install.sh`, and `ctest` on a configured `panel/build`.
5. Commit, run `packaging/release.sh` and `packaging/test-pacman.sh`, then `site/build.py` and `site/check.cjs`.

## Preparing public releases

1. Use the confirmed GitHub owner in `./packaging/release.sh --repo OWNER/omaspaces`. This generates files locally under `dist/OWNER/0.8.1`. It never pushes or uploads. Recheck `COMMIT` and rerun the pacman test against that directory.
2. Tag that exact commit `v0.8.1` and attach both generated archives and `SHA256SUMS` to the matching GitHub release. The source recipe expects the attached archive. Check the checksums against the files downloaded from the public release.
3. For each recipe, use a fresh directory and an empty source cache. Review `PKGBUILD` and the maintainer identity, run `makepkg --verifysource`, then `makepkg --printsrcinfo | cmp .SRCINFO -`. Build and test with clean Arch dependencies before submission. The local build uses cached release files and cannot verify public URLs.
4. Submit only `PKGBUILD` and `.SRCINFO` to the matching AUR Git repositories after verifying name availability and AUR account access. The `-bin` variant provides and conflicts with `omaspaces`. Keep binaries and source archives on the release page.
