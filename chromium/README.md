# OmaSpaces full browser development build

This is a downstream source build for x86_64 Arch Linux on Wayland. The installed CEF preview remains separate. These sources are experimental. A successful launcher build alone does not produce Chromium.

## Build

The [pinned Arch recipe](https://gitlab.archlinux.org/archlinux/packaging/packages/chromium/-/blob/e76b496ed0dc97d50c952353b55c8564a0617ac1/PKGBUILD) supplies Chromium 159.0.8154.58, its source checksum, the matching Crubit revision, distro patches and toolchain options. The script omits the distribution API key, its OAuth override and the Arch launcher. It builds the chrome and chrome_sandbox targets. Keep the system toolchain compatible with that revision. This pin is for development only.

Install the Arch recipe's runtime and build dependencies, including gn, ninja, clang, lld, compiler-rt, esbuild, Go, gperf, Java, Node, TypeScript, Rust, rust-bindgen, rust-src, rustc-dev and vulkan-headers. Use a dedicated build directory outside the checkout with ample space for the sources, object files and final link. On the first build the script downloads the source and prepares it once. Run as a normal user from the repository root.

```sh
export OMA_BUILD_ROOT="$HOME/Projects/omaspaces-chromium-build"
OMA_JOBS=7 OMA_LOAD=13 nice -n 10 chromium/build.sh
ROUNDS=30 chromium/check.sh
```

Re-run the same build command after interruption to reuse the Ninja database. Use a fresh build directory if preparation failed before the .prepared marker. Linux desktop builds need working Chromium sandbox support. No browser defaults, global shortcuts or installed profiles are changed by either script. The checks use Sway with a virtual output only. They require the regular Rust probe build dependencies including the CEF headers. Pass an absolute path to check.sh to measure a control executable instead. This skips launcher-specific assertions. An absent downstream executable fails the default check.

## Launcher

After a successful build, run the launcher from the output directory. Multiple user data directories can run independently. Settings, tabs and extension arguments are startup options. Quit that profile before changing its startup options. The launcher reads the current Omarchy palette once before starting the process. The downstream patch supplies toolbar, location bar, frame and tab colors. It preserves forced colors and high contrast.

```sh
cd "$OMA_BUILD_ROOT/chromium-159.0.8154.58/out/Release"
export OMASPACES_PROFILE=trial
./omaspaces-chromium settings
./omaspaces-chromium tabs vertical
./omaspaces-chromium tabs compact
./omaspaces-chromium tabs horizontal
./omaspaces-chromium extensions
./omaspaces-chromium dev /absolute/path/to/unpacked-extension
```

The developer option uses the unpacked build in place for one launch. Use a named development profile. It does not install an extension from the store.

## Bookmarks

The Rust launcher also works independently for offline transfers. Use a Chromium Bookmarks JSON file and a new destination name. Close the exporting profile first. The importer accepts the bookmark bar, other and mobile roots. Folder hierarchy, names, URLs, IDs and dates are retained. The transfer excludes sync metadata, other profile files and extension state. Existing user directories and export files are refused. This is a one-time transfer, with no merge support.

```sh
cargo build --manifest-path chromium/Cargo.toml --release --locked
bin=chromium/target/release/omaspaces-chromium
OMASPACES_PROFILE=example "$bin" import-bookmarks /path/to/Bookmarks
OMASPACES_PROFILE=example "$bin" export-bookmarks /path/to/new-export.json
```

## Validation boundary

The browser API test uses a disposable extension to read the imported bookmark tree twice, exports the file, and repeats in another profile. The extension tests cover local MV3 scripts and persistence across restarts. The Rust probe tests a background tab with a local form. It uses a private debugging pipe only in a test profile. The launcher has no debugging flags. Use COMPARE_DELAY=1 to interleave a control with the original 300 ms startup allowance.

The native task controller, in-browser transfer UI, store installation, durable handoff and release packaging still require separate verification and implementation. See [the full-browser study](../docs/CHROMIUM.md).

## Local Arch staging

Run `chromium/check-stage.sh` after compiling the launcher to make and extract a disposable test package using stock Chromium. For the downstream build, run `OMA_PACKAGE_AFTER_CHECK=1 ROUNDS=30 chromium/check.sh` from the repository root. This runs makepkg locally only after the downstream checks pass. The script compares the extracted browser and launcher byte for byte with the build outputs, validates the desktop file and writes the package and SHA256SUMS to a digest directory under $OMA_BUILD_ROOT/packages. It does not install or upload the package. The package uses the local verified output and keeps the preview executable, desktop file and profile data separate from CEF. Uninstalling the preview package leaves profiles intact. Do not distribute this development package without a dependency and license review.

## Profile and extension inventory

Run `omaspaces-chromium profiles` to enumerate named local OmaSpaces profiles and the profile lists in standard Chrome and Chromium configuration directories. Run `omaspaces-chromium inspect-profile DIR` with a specific profile folder, such as a test profile's Default directory. The JSON result reports bookmark file availability and extension IDs, source, disabled state and unpacked paths when recorded. Some unpacked entries lack display names. These commands do not run on normal startup.

Use `omaspaces-chromium store ID` to open a selected store listing for review. Use `omaspaces-chromium dev DIR` with a separate development profile for local code. Neither command transfers extension settings or signs in to websites.

## Settings and compact tabs

The downstream patch targets the People page in Settings. It shows the current Chromium profile name and directory, provides a copy button and requests four category counts only when the user clicks Profile data. The bookmark transfer row opens the native bookmark manager, where wide windows show import and export buttons and narrow windows keep the menu. The extension row opens the native extensions manager. Neither row performs a full profile migration. The offline JSON commands above are separate.

The **Import extensions** action starts the [source chooser](#extension-queue)
for the current named OmaSpaces profile. The native handler takes the profile
path from Chromium. It accepts only the Default directory in a launcher-managed
root. Other profiles and missing helpers report an unavailable launcher.
The picker requires Python and Zenity. It opens store listings for approval.
Launching the helper does not establish that the user completed the import.

Use tabs compact at startup for a collapsed vertical strip with hover expansion. Use tabs vertical to expand it or tabs horizontal to return to the tab bar. An ordinary launch leaves these layout preferences alone. The narrow-window design takes inspiration from BrowserOS Neo. No BrowserOS code or runtime is required.

Run node chromium/check-settings.mjs with Node 26 to test the settings handlers with test proxies. The default downstream check also opens the actual Settings view, requests category counts, verifies the profile directory and tests all three tab preferences on a private Wayland output. A control binary checks the stock view only. The patch still needs a linked downstream run and a visual check at laptop scale.

### Moving and reloading local extensions

Use `omaspaces-chromium inspect-dev DIR [PREVIOUS_ID]` before launching a moved checkout. The command reads the manifest without opening a browser, reports the predicted ID and compares it with an optional previous ID. A true changed field means Chromium may see a different extension with empty storage. The estimate uses the decoded manifest key when present or the absolute Linux path otherwise. Use a plain directory path without symlinks or parent components. Chromium may normalize aliases differently. The preview expects strict JSON and standard base64 keys. Confirm the actual ID in the extensions manager. The inspect-profile command also reports manifestPresent for recorded absolute unpacked paths.

For live development, start a separate named profile with the dev command. Enable Developer mode in that profile's extensions manager, rebuild the extension, use Reload on its card and refresh affected tabs. The Chrome process can stay open. The launcher does not enable Developer mode automatically. See [the reload and storage checks](../docs/CHROMIUM.md#local-extension-development).

### History preview and export

Use `omaspaces-chromium inspect-profile DIR` to count bookmarks and visible HTTP(S) history URLs without listing the visited addresses. The preview runs only on request. An unavailable History database is reported separately from a zero count. A null bookmarkCount indicates missing or unreadable bookmark data.

Close the source profile and run `omaspaces-chromium export-history DIR OUTPUT.json` with its profile directory and a new filename. The launcher streams the SQLite JSON result to disk. Each row contains URL, title, visit and typed counts, and the original Chromium timestamp as a decimal string. Hidden entries, non-web URLs and individual visit records are excluded. This exports a URL summary. Import into the browser's native history service remains open. The Arch sqlite package supplies the read-only CLI.

### Measuring concurrent work

Run `ROUNDS=3 chromium/check.sh /usr/lib/chromium/chromium` for a stock control including 100 handoffs and 100 paired four-tab snapshot reads. Use `chromium/resources.sh /usr/lib/chromium/chromium` separately to measure switching, background reads and memory recovery over four minutes. Omit the browser argument to exercise the local downstream. Both use a disposable profile on a virtual output. See [measurements and limitations](../docs/CHROMIUM.md#concurrent-task-reads-and-explicit-return).

### Saved tasks

Run `OMASPACES_PROFILE=trial omaspaces-chromium tasks` to print saved labels and the human ownership flag as JSON. This works while the browser is closed. An unused profile returns an empty list without creating any files. The command reads the selected downstream profile only. The CEF preview uses a separate task store.

The earlier [single-page controller](tasks.rs) runs in the Chromium integration probe. Ordinary browsing does not create task records. Use `python3 tests/chromium_tasks.py` after building the launcher to test malformed records and measure listing overhead. See [restart results](../docs/CHROMIUM.md#saved-task-recovery) for the scope of the browser test.

### Omarchy start page

Run `omaspaces-chromium start` or use **Open OmaSpaces start page** in the desktop actions. The Rust launcher uses the current Omarchy palette to render the existing pixel landscape and search box. It writes the page to the selected profile's directory under `$XDG_STATE_HOME/omaspaces-chromium` and skips unchanged writes. Reopen it after changing themes. This is an explicit start action. Native Ctrl+T, the default search provider and the browser's startup preferences stay unchanged. The page itself uses DuckDuckGo.

To inspect the same page in a stock browser, `omaspaces-chromium start-page` prints a standalone HTML document to stdout. The stock browser supplies its own toolbar and tabs. A stock preview cannot validate downstream toolbar colors or the patched Settings UI.

The control test runs the real launcher with a temporary Chromium test executable and disposable state. It checks palette application, the canvas and search controls at three viewport sizes and scale factors, direct navigation and Unicode search against a loopback fixture. Run `OMA_CHROMIUM_BIN=/usr/lib/chromium/chromium python3 tests/chromium_start.py` after building the launcher.

### Incremental builds

The Arch build function amends compiler flags before GN generates Ninja files. Keep those exports in scope through the Ninja invocation. Regeneration with different flags can invalidate thousands of existing objects. Use the same build script and output tree when resuming. Set `OMA_JOBS` and `OMA_LOAD` before launch to tune parallelism. Ninja resets its displayed counter when resumed and may shrink its work queue after checking generated files. Avoid adding counters across runs.

The first run of the integration check also needs Node for the [two-client Chromium exercise](../docs/CHROMIUM.md#javascript-client-with-full-chromium).

The [multi-page JS recovery test](../docs/CHROMIUM.md#durable-javascript-tasks) also uses the selected profile. The offline tasks command includes a `pages` array for these groups and keeps the original response shape for single-page records. Task names can repeat. Obtain current IDs from the live controller before reattaching. The launcher and integration probe share the same multi-page adapter.

### Foreground agent controller

Start a dedicated test profile with no running browser for that profile. Keep this terminal open. The launcher owns the browser pipe and accepts user commands here.

```sh
OMASPACES_PROFILE=trial omaspaces-chromium agent
```

After the ready message, run a script in another terminal. Node 22 or later runs the embedded client. Each call to `nodejs` starts a new Node process and reuses the same browser and tabs.

```sh
OMASPACES_PROFILE=trial omaspaces-chromium nodejs <<'JS'
const task = await createTaskSpace('Reading', {durable: true})
await task.page().goto('https://example.org/')
console.log(task.spaceId, await task.page().snapshot())
await task.handOff()
await task.waitForControl()
console.log(await task.page().snapshot())
JS
```

In the first terminal, type `list` to see current IDs. Use `return 1` with the actual ID to switch back to the initial tab and let the script continue. Use `quit` for a clean browser shutdown. After restart use `show 1` with the current ID to reopen a pending handoff before returning it. Reattach a detached task from a new script with `reattachTaskSpace(id)`. The original JavaScript process and its call stack do not resume after browser exit.

The [launcher check](../tests/chromium_controller.py) runs three browser sessions, five JS clients and native task commands on private Wayland. It exercises trusted input, batch reads, explicit return, a pending handoff across restart, duplicate controller rejection and socket cleanup. Run `ROUNDS=1 chromium/check.sh /usr/lib/chromium/chromium` for stock Chromium or omit the path to exercise the local build. The check scripts the terminal commands. Native panel controls remain pending.

### Native task commands

Use the same profile as the running foreground controller. The `task` client prints one JSON value, returns a nonzero exit code on errors and needs no Node installation. The separate `tasks` command reads saved checkpoints offline. Use the live list for controller IDs.

```sh
export OMASPACES_PROFILE=trial
id=$(omaspaces-chromium task create --durable Reading)
omaspaces-chromium task goto "$id" p1 https://example.org/
omaspaces-chromium task snapshot "$id" p1
omaspaces-chromium task handoff "$id" p1
omaspaces-chromium task wait "$id" 300000
```

| Command after `task` | Result |
| --- | --- |
| `list`, `pages ID` | Live tasks or the page labels of a task |
| `create [--durable] NAME`, `attach ID` | New numeric ID or confirmation of attachment after restart |
| `goto ID PAGE URL` | Navigate a named page, creating it if needed |
| `snapshot ID PAGE`, `ax ID PAGE` | Text or accessibility tree |
| `snapshots ID PAGE...` | Ordered group of one to four reads |
| `read ID PAGE [ID PAGE...]` | One to four ordered reads across attached tasks |
| `fill ID PAGE TARGET TEXT`, `click ID PAGE TARGET` | Use a CSS selector or a current accessibility reference |
| `handoff ID PAGE`, `control ID`, `wait ID MS` | Request user input, check ownership or wait up to 86,400,000 ms |
| `finish ID [KEEP...]` | Retain only the given labels. Omitting all labels removes the task |

Only the controller terminal accepts `return ID`. The foreground launcher signals waiting clients after the user returns that task. Other tasks keep waiting. A timeout ends the wait and leaves ownership unchanged. The JS client uses the same event path for `waitForControl()` in this launcher. The CEF preview retains its polling behavior.

### Selective tab import

Use a closed source profile directory. Run `omaspaces-chromium session-status DIR` to check the newest numeric session across `Sessions/` and `Sessions_Encrypted/`. The result describes the header only. A supported header can still contain malformed commands. Run `omaspaces-chromium inspect-tabs DIR` to print the saved web URLs and selection tokens in window and tab order. This offline operation does not start Chromium. With a foreground controller running on a separate destination profile, pass the desired tokens in order.

```sh
export OMASPACES_PROFILE=trial
omaspaces-chromium task import-tabs Reading "$source_profile" "$token_a" "$token_b"
```

The result is a task ID. Its labels start at `p1`. Repeated addresses are collapsed. Listing the group or restarting the controller leaves pages unloaded. Use `task snapshot ID p1` to read one page in the background or `task handoff ID p1` to bring it to the foreground. After restart use `task list` and `task attach ID` first.

The client reads the newest numeric `Session_*` file again when you submit the selection. It rejects missing or changed tokens before creating any task. Repeating the same import under the same name returns the existing ID without changing ownership or attachment. A conflicting selection requires a new name. See [format coverage and results](../docs/CHROMIUM.md#saved-tab-selection).

### Import a text export

If the session is encrypted or unsupported, export the tab URLs from the source
browser or paste them into a UTF-8 text file, one HTTP or HTTPS address per
line. Blank lines are ignored. Use the same file for preview and import.

```sh
omaspaces-chromium inspect-urls urls.txt
omaspaces-chromium pick-urls urls.txt > selection.html
# Open selection.html locally, choose tabs and save the selection.
OMASPACES_PROFILE=trial omaspaces-chromium task import-urls Reading urls.txt --selection "$HOME/Downloads/omaspaces-tabs.json"
```

The trial controller must be running. Import also accepts individual tokens
from `inspect-urls`. The selection uses the order of the file. The text format
does not preserve windows, credentials or website state.

### Graphical selection preview

The picker shows 50 rows per page. Search covers all rows. Select visible
checks all matches across pages. Clear all removes even hidden selections.

Run `omaspaces-chromium pick-tabs "$source_profile" > selection.html` on a disposable source. Open that local HTML file in a browser. It contains the preview URLs. Search, select individual rows or all visible rows, then choose **Save selection**. Filtering preserves previous choices. The downloaded JSON contains only the selection tokens, ordered as in the source. Run the following command with the destination controller active.

```sh
OMASPACES_PROFILE=trial omaspaces-chromium task import-tabs Reading "$source_profile" --selection "$HOME/Downloads/omaspaces-tabs.json"
```

This standalone preview uses the current Omarchy palette and the browser language. Native Settings integration is pending. Run `OMA_PICKER_TEST=1 ROUNDS=1 chromium/check.sh /usr/lib/chromium/chromium` with Playwright available to Node to exercise the selection download against a real disposable session.

### Extension data preview

Run `omaspaces-chromium inspect-extension-data SOURCE DEST` with two existing profile directories. This reads extension preferences and checks the presence of Local Extension Settings, Sync Extension Settings and extension IndexedDB directories. It skips unrelated history and bookmark inventory. No extension database is opened or copied.

The report distinguishes missing installations, absent data, conflicts, managed or unpacked installations and other unsupported sources. The report includes both manifest versions. Missing or different versions produce `version-missing` or `version-mismatch` and preserve the list of storage conflicts. A `ready` entry requires matching store versions and no observed directory conflict. This does not guarantee storage compatibility or transfer any preferences.

### Cooperative MV3 preferences

An extension author can bundle [extension-preferences.mjs](extension-preferences.mjs)
and declare a small set of portable settings. The extension needs the storage
permission. Run the calls inside the extension and serialize them with its own
writes.

```js
import { extensionPreferences } from './extension-preferences.mjs'
const prefs = extensionPreferences(1, { theme: 'string', compact: 'boolean', size: 'integer' })
const packet = await prefs.snapshot() // source profile
// Transfer the packet through the extension's own export/import UI.
const rows = await prefs.preview(packet) // destination profile
// After the user reviews rows and selects a policy:
const receipt = await prefs.apply(packet, 'keep') // or 'replace'
await prefs.rollback(receipt) // only if the user requests undo
```

Keep receipts on the destination. Undo in reverse order. A later edit to an
imported value prevents undo from overwriting it. The adapter checks extension
ID and schema version independently of the read-only installation report.
For a ready-made options page, bundle [preference-picker.mjs](preference-picker.mjs)
beside the adapter. Add a container with id `preferences` and initialize the
picker from the extension's own module.

```js
import {extensionPreferences} from './extension-preferences.mjs'
import {mountPreferencePicker} from './preference-picker.mjs'

const settings = extensionPreferences(1, {theme: 'string', compact: 'boolean'})
const unmount = mountPreferencePicker(document.querySelector('#preferences'), settings)
```

Export a JSON file in the source extension, then select that file in the
destination extension. Review keys, deselect unwanted changes and apply.
The panel keeps conflicting destination values unless you select overwrite.
It lists key names and status. The file itself contains the declared values.
Undo is available until the page is closed, reloaded or unmounted.
Call `unmount()` when removing the panel. This workflow requires participation
from the extension developer. It cannot import arbitrary extension databases.

### Profile transfer preview

On Wayland, the optional Zenity 4 source chooser uses a temporary GTK stylesheet
derived from the active Omarchy palette. It prints one selected source directory.
Cancellation exits without printing a path. Run from the repository root with
an existing destination profile directory in `destination`.

```sh
launcher=chromium/target/release/omaspaces-chromium
source_profile=$(chromium/choose-profile.py "$launcher") &&
  "$launcher" plan-migration "$source_profile" "$destination" > transfer.html
```

Open the local file to compare extensions, inspect separate local and account
bookmark counts, check history availability and choose tabs. A dash means
the category was absent or unreadable. Close the source browser before
generating the report for a consistent snapshot. An empty directory can stand
in for a new destination. The report contains profile paths and may include
URLs. Keep it local and regenerate it after a theme or source change.

The picker lists only named store extensions missing from the destination.
It omits apps, themes, shared modules and managed or unpacked entries.
Enabled extensions appear first. Disabled extensions start in a collapsed
group. Expanding it selects nothing. Collapsing it preserves explicit choices
and shows the selected count. IDs are used internally for selection and store URLs. Selecting an
entry displays a store link. Installation remains a separate user action.
The tab download works with `task import-tabs`. For an exported list, add
`--urls FILE` to the preview and use `task import-urls` with that file.
The preview does not write to either profile. Native Settings integration
and a combined import action are pending.

### Extension queue

The local Arch package includes an **Import extensions** desktop action.
It uses Python 3 and Zenity 4 on Wayland. Enter the destination profile name,
choose a Chrome or Chromium source and check the extensions you want.
The button opens one Chrome Web Store tab per selected missing extension
in the named destination. Approve installs there. Cancel closes the chooser
without launching the destination. No JSON exchange is needed.

From a checkout, point the script at a launcher installed beside its browser:

```sh
chromium/choose-profile.py "$launcher" --restore-dialog
chromium/choose-profile.py "$launcher" --restore work
```

For a known source and destination, use
`OMASPACES_PROFILE=work "$launcher" choose-extensions "$source_profile" --store`.
Use `--prompt` instead only after rebuilding the downstream with the native
installer patch. The temporary chooser profile is separate from the destination.
It is removed on normal exit. Existing extensions are rechecked on confirmation.

#### Offline list

In the transfer preview, select extensions and choose **Save list (JSON)**.
Store links open in the browser viewing the preview. To target a specific
OmaSpaces profile, use the saved selection with the launcher instead.

```sh
export OMASPACES_PROFILE=work
selection="$HOME/Downloads/omaspaces-extensions.json"
"$launcher" restore-extensions "$source_profile" "$selection"
"$launcher" restore-extensions "$source_profile" "$selection" --store
```

The default command only reports status. The destination is the Default
directory under the named OmaSpaces root. Use the same destination when
generating the preview. The selection records IDs in order, without binding
them to paths or versions. The launcher checks the source again. Missing,
ineligible or repeated IDs invalidate the request. The store command opens
one pending listing. Confirm installation in the browser, close it to flush
preferences and repeat. Installed, disabled and conflicting entries are
skipped. A completed queue does not launch a browser.

With a downstream binary rebuilt **after** applying the extension patch, use
`--prompt` instead of `--store` to request consecutive native installation
dialogs. Start with the destination closed. Stock and older builds ignore
the native switch and can only show the extensions manager. Recheck status
after closing the browser. A disabled source item explicitly selected for
reinstallation may start enabled. No extension settings are copied.
