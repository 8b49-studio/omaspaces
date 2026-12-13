# OmaSpaces website

The website runs from disk or a static web host, including a subdirectory. It uses no analytics or remote assets. The demo simulates control of three example windows. The gallery shows screenshots from the source release.

## Build

Use Python 3.11 or later. First [build the matching release](../packaging/README.md) or supply its directory. The builder checks the source archive against the adjacent SHA256SUMS. Only use release files you trust.

```sh
python3 site/build.py
# Or specify a release directory containing assets/
python3 site/build.py dist/OWNER/0.8.0
```

Open `dist/site/index.html`. The ZIP in `dist/` contains only the web assets, source download and verification files. Unpack it into an empty directory on the host. The scripts do not publish anything. Keep the Git checkout and the package build directories outside the web root.

## Check

With Playwright available to Node and a local Chrome installation, run the checks from the repository root.

```sh
CHROME_BIN=/usr/bin/google-chrome-stable node site/check.cjs
(cd dist/site && sha256sum -c SHA256SUMS)
```

Pass an unpacked site directory to `check.cjs` to test the ZIP separately. Test the appearance with the Jade, Tokyo Night and Gruvbox palettes. The page selects Polish for a Polish browser, otherwise English. It stores only the chosen language and theme in local storage.

## Assets

The original pixel landscape is drawn by `lookout.js`. Space Grotesk variable Latin and Latin Extended come from [Fontsource 5.2.10](https://www.npmjs.com/package/@fontsource-variable/space-grotesk/v/5.2.10) under the [SIL Open Font License](fonts/OFL.txt). Source releases omit the website directory.
