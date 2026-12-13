# OmaSpaces website

[OmaSpaces](https://omaspaces.8b49.cc) is a project by [8B49 Studio](https://8b49.cc). The [site source](https://github.com/8b49-studio/omaspaces/tree/main/site) runs from disk or a static host, including a subdirectory. The page loads its assets locally and uses no analytics.

Select the train window and choose **Take control**, then **Hand to agent**. The demo remembers who controls each window while you switch tasks. The background moves while the agent works in the selected window. It stays still when you take control or enable reduced motion. The demo simulates the handoff. **App screenshots** opens images from the source release.

## Build

Use Python 3.11 or later. First [build the matching release](../packaging/README.md) or supply its directory. Use release files you trust. The builder checks the source archive against the adjacent `SHA256SUMS` and compares its version with `Cargo.toml`.

```sh
python3 site/build.py
# Or specify a release directory containing assets/
python3 site/build.py dist/8b49-studio/0.8.1
```

Open `dist/site/index.html`. If the builder lists unexpected files in `dist/site/`, check them and remove obsolete outputs before you rebuild. The builder leaves those files untouched.

For version 0.8.1, serve the contents of `dist/site/` or unpack `dist/omaspaces-site-0.8.1.zip` into an empty web root. Both contain the same files, including the source download and its checksum. Keep the Git checkout and package builds outside the web root. The scripts do not publish anything.

## Check

With Playwright available to Node and a local Chrome installation, run the checks from the repository root.

```sh
CHROME_BIN=/usr/bin/google-chrome-stable node site/check.cjs
(cd dist/site && sha256sum -c SHA256SUMS)
```

The Chrome checks cover keyboard and touch control, mobile layouts, reduced motion, both languages, the gallery, and the SHA-256 digest of the downloaded archive. To test the ZIP, pass its unpacked directory to `node site/check.cjs` with the same `CHROME_BIN` setting.

The page selects Polish for a Polish browser and English otherwise. It stores only the chosen language and theme in local storage.

## Assets

The original pixel landscape is drawn by `lookout.js`. Space Grotesk variable Latin and Latin Extended come from [Fontsource 5.2.10](https://www.npmjs.com/package/@fontsource-variable/space-grotesk/v/5.2.10) under the [SIL Open Font License](fonts/OFL.txt). Source releases omit the website directory.
