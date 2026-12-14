# Full Chromium as a daily browser

14 December 2026. **Decision: prototype a small downstream Chromium distribution.** Keep the installed Rust/CEF preview and its profiles intact until the replacement passes the release checks below. No Chromium fork was built or installed in this experiment.

## What Ego Lite ships

The [public repository](https://github.com/citrolabs/ego-lite/blob/aa6659cf86bb3e0e16625baa1d5785bbad0e38f5/AGENTS.md) distinguishes its MIT automation harness and skill from the proprietary browser. A [project contributor](https://github.com/citrolabs/ego-lite/issues/197#issuecomment-5142465738) describes native bindings and Chromium debugging support.

We inspected the [official arm64 macOS installer](https://cdn.ego.app/setup/macos/arm64/egolite-Y7MbxKIuhzFB.dmg) on Linux without launching the app. The URL can change contents. The inspected DMG SHA-256 was `1c807f4f72482551fd2a61f5efaf9f525170b9927f6f7f096b331d2aa0f5d035`. The app and framework plists reported 0.6.5.30, revision `5fa94d44aa0c812a4faa63d257f4f2803ed4840c`. The main framework contained `_ChromeMain`, `EgoBrowserView`, `EgoToolbarView`, `EgoVerticalTabStripTopContainer` and internal settings and extension URLs. This is strong evidence for custom Chromium browser code. It does not identify their precise patch set, exact Chromium revision or Google arrangements. No vendor binary or code was imported.

## What worked on stock Chromium

The [Rust experiment](../examples/chromium_probe.rs) runs Arch Chromium 159.0.8154.58-3 with a disposable user directory and a private CDP pipe. It imports the existing [page driver](../src/page.rs) unchanged. The production design would use native browser APIs. No shell overlay is required.

The [fixture](../tests/chromium_probe.py) loads a regular page and creates a background tab. It checks hidden state, reads an AX reference, fills a unique value, dispatches one click and requires a trusted event, matching value and hidden document at receipt. It samples the original page's visible state after each receipt. The next navigation checks both cookie and localStorage. Relaunch uses the same profile and origin. It does not measure continuous OS focus, visible animations or account login.

A direct click initially produced no receipt even with the existing 300 ms startup allowance. A separate control run with NO_FRAME=1 also failed. Requesting a 1×1 surface capture before the click passed all 120 receipts over 30 fresh/restart pairs. No image was saved and clicks were never retried. Determine the real frame readiness signal in the native build before relying on this workaround.

[Raw samples](chromium-probe.jsonl) use an isolated Sway Wayland output on the same laptop with the full browser executable. Fresh first receipt median/p95 was 676/741 ms, restarted 681.5/744 ms and subsequent 42/48 ms. Timing starts in Rust before spawning Chromium or just before the second navigation and ends after the visibility check. Bash launch and the initial click delay are included. Unlike the CEF benchmark this excludes a fresh Node client, compositor dispatch and task management. No relative speed claim follows.

Reproduce with Arch Chromium, Python, Sway and the regular project build dependencies.

```sh
cargo build --release --locked --example chromium_probe
CHROMIUM_PROBE=1 ROUNDS=30 tests/headless.sh
```

## Implementation boundary

* Pin [Chromium 159.0.8154.58](https://github.com/chromium/chromium/tree/dddaafb376caed960222ec039fe068737c3bb2db) for this experiment. Start a shipping branch on a maintained stable revision. Track the upstream revision, GN arguments, toolchain, patch order, licenses and package checksums. Follow the [Brave approach](https://github.com/brave/brave-core/blob/a16aa5b95e317e2562e365fba886fab75976a35e/docs/best-practices/chromium-src-overrides.md) of keeping additions separate and minimizing upstream edits. Do not copy Brave or Ego implementation code.
* Build the full Linux chrome target with a distinct brand, desktop ID, profile directory and update channel. Preserve native history, downloads, settings and extension management. Verify extension installation, codecs, DRM and password storage individually. The host has 16 logical CPUs, 30 GiB RAM and about 403 GiB free on the project volume. This clears the [documented minimum](https://chromium.googlesource.com/chromium/src/+/main/docs/linux/build_instructions.md). Build duration and peak space remain unmeasured.
* Own tab creation and activation in C++ via [TabStripModel](https://github.com/chromium/chromium/blob/dddaafb376caed960222ec039fe068737c3bb2db/chrome/browser/ui/tabs/tab_strip_model.h). Bind task labels to tab identities across navigations. Use the existing [vertical tabs](https://github.com/chromium/chromium/tree/dddaafb376caed960222ec039fe068737c3bb2db/chrome/browser/ui/views/tabs/vertical), [toolbar](https://github.com/chromium/chromium/blob/dddaafb376caed960222ec039fe068737c3bb2db/chrome/browser/ui/views/toolbar/toolbar_view.h) and [settings](https://github.com/chromium/chromium/blob/dddaafb376caed960222ec039fe068737c3bb2db/chrome/browser/ui/webui/settings/settings_ui.cc) for ownership, theme and preferences. CEF Views widgets must be replaced.
* Keep the Rust CLI, page driver, local profile selection, JS task API and bar protocol. Extract task state from CEF references before connecting it to native tabs via [Rust interop](https://chromium.googlesource.com/chromium/src/+/refs/heads/lkgr/docs/rust/ffi.md). Preserve cancellation, ownership checks and detached recovery. The test pipe is only a way to exercise the page driver.

## Gates before switching the default

1. Produce an installable branded build, repeat the build on a second stable revision, measure update effort and verify rollback. Keep CEF data separate. Never point two browsers at the same live profile.
2. Have the user test manual sign-in, MFA, restart and sign-out on Google and representative work sites. [Google may reject automated or embedded browsers](https://support.google.com/accounts/answer/7675428?hl=en). A full build alone cannot guarantee successful sign-in. [Chrome Sync is restricted](https://blog.chromium.org/2021/01/limiting-private-api-availability-in.html). OAuth for a desktop integration does not create Google website cookies.
3. Exercise ordinary browsing for a week including extensions, meetings, downloads, uploads, popups, clipboard, IME, video, sleep and crash recovery. Check bookmarks and history survive package upgrades.
4. Repeat the [original acceptance tests](PLAN.md) on identical hardware and client paths. Include 100 handoffs, real foreground monitoring, 30 restart pairs, 32 tabs, p95 switch under 100 ms and idle memory recovery. Only then consider changing the default browser.

## Chrome migration and extension compatibility

Target the full browser build. The CEF preview does not have a migration wizard.

### Profile transfer

Follow Ego Lite's profile settings. Offer **Import from another browser** and **Export your data** on each profile. Each transfer runs on request and leaves the source intact. Keep each profile in its own directory. Never share a live data directory between browsers.

In the Omarchy trial, BrowserOS Neo's first-run flow did not complete the Chrome import. Running **Import bookmarks and settings** from Settings produced a success message for bookmarks and settings. That message did not verify passwords or signed-in sessions.

For OmaSpaces, show the selected profile, let the user open its folder or copy its path, and list bookmarks, passwords, history, autofill, cookies, extensions, passkeys and web apps. Show counts where available. Distinguish categories that support file export from those that only offer folder access or are unavailable. Let users select supported categories and report transferred, skipped and failed items separately.

Use the platform's supported password transfer flow. Explain when OS encryption or device binding prevents reuse of passwords, cookies or passkeys. Opening a profile folder alone does not establish that a session can move to another machine.

Test with two isolated profiles and synthetic data. Skip or interrupt onboarding, then import from Settings. Export selected categories and import them into a fresh profile. After restart, compare the actual items with the selection, check that excluded data stayed out and repeat the import to detect duplicates.

### Implementations worth studying

* [Brave's profile reader](https://github.com/brave/brave-core/blob/a16aa5b95e317e2562e365fba886fab75976a35e/common/importer/chrome_importer_utils.cc) enumerates profiles and filters extension IDs using preferences, store origin, type and enabled state. Its [installer](https://github.com/brave/brave-core/blob/a16aa5b95e317e2562e365fba886fab75976a35e/browser/importer/extensions_import_helpers.cc) handles store installation and separate local settings and IndexedDB transfer. These files carry MPL 2.0 notices.
* BrowserOS has [Linux profile discovery](https://github.com/browseros-ai/BrowserOS/blob/43eee9472174ca070cab1213468455133779554a/packages/browseros/chromium_patches/chrome/browser/importer/importer_list.cc), a [store ID reader](https://github.com/browseros-ai/BrowserOS/blob/43eee9472174ca070cab1213468455133779554a/packages/browseros/chromium_patches/chrome/utility/importer/browseros/chrome_extensions_importer.cc) and [installation callbacks](https://github.com/browseros-ai/BrowserOS/blob/43eee9472174ca070cab1213468455133779554a/packages/browseros/chromium_patches/chrome/browser/importer/profile_writer.cc). The repository has an AGPLv3 root license. Both projects are design references. No implementation was copied.
* [Vivaldi](https://help.vivaldi.com/desktop/appearance-customization/extensions/) offers both import and ordinary Chrome Web Store installs. [Edge](https://learn.microsoft.com/en-us/microsoft-edge/extensions/) documents API differences, particularly identity and payments. Test the store and each important add-on on the actual distribution.

### Proposed first-run and Settings flow

1. List Chrome and Chromium profiles by name. Let users choose the source, new destination and categories. Load extension details on demand. Keep this work off the normal startup path.
2. Preview bookmarks, history, open tab URLs and eligible store extensions. Show disabled, managed, unpacked or unsupported items separately. Leave open tabs unloaded until selected. Use the native profile writer, with duplicate detection for a resumed transfer.
3. Reinstall selected store items by ID using normal browser consent and update handling. Track progress per item, retry only failed items and preserve user choices. Reapply toolbar pins after a successful install. Offer supported extension-specific settings transfer separately. Do not assume that sign-in, a password vault, native messaging hosts or synced state travel with the extension. Use supported password import and let the user handle sign-in.
4. Verify the source is unchanged, profile isolation, cancel/resume, duplicate-free reruns, missing store items, popup UI, service workers, extension options, keyboard shortcuts, updates and persistence across two restarts. Measure time to first usable tab separately from download completion. Keep the default browser unchanged during import.

### Reproducible baseline

Run `python3 tests/chromium_extensions.py` on Arch Chromium. Version 159.0.8154.58 executed a local Manifest V3 content script in two disposable profiles. A control profile and a restart without the unpacked extension flag both returned the original page. This only tests the extension runtime. Store installs, automatic updates, real profile migration and the future branded build remain unverified.

### Local extension development

Treat unpacked extensions as a separate source in the migration wizard. Offer to select the local build directory containing manifest.json, show its path and ID, and keep the link to the working tree. Never substitute a Web Store release for a development build. Report a missing directory or changed ID explicitly. Keep a persistent development profile and a disposable clean profile for first-run tests. Use separate profiles when testing release and local builds with the same ID.

Build the Rust launcher first with `cargo build --manifest-path chromium/Cargo.toml --release --locked`. Run `python3 tests/chromium_dev.py` on Arch Chromium. The fixture checks the predicted ID against the executing extension. A restart in the original directory preserved both chrome.storage.local and extension-origin IndexedDB. A clean profile started empty. Moving the unkeyed directory changed the ID and the new extension saw neither marker. Moving a fixture with a fixed manifest key preserved the ID and both markers in the same profile. This does not transfer state across profiles.

Run `timeout 35 python3 tests/chromium_reload.py` to exercise the same reload API as the native extensions manager. In a disposable profile, starting an unpacked build from the command line alone allowed the initial load but reloading left it disabled with unsupportedDeveloperExtension. The test uses the standard Developer mode setting in that temporary profile, reloads the extension and refreshes the affected tab. It independently checks the content script build, service worker build, ID and previous storage marker. The launcher leaves the user's settings alone.

Stock Arch Chromium 159 completed 20 reloads in ten processes during a concurrent local build. The median time from reload request through the refreshed page receipt was 90 ms and nearest-rank p95 was 172 ms. The [full sample](chromium-reload.jsonl) preserves run order. Earlier runtime.reload and worker-only trials did not verify fresh code. This passing test specifically exercises the native manager and an explicit page refresh. Cross-profile settings import remains open.

## Downstream implementation and startup experiment

The [development build](../chromium/README.md) applies a small source patch to Chromium 159, compiles a separate Rust launcher and keeps each profile outside the CEF and system Chromium directories. The Rust bookmark importer and exporter were checked against stock Chromium using chrome.bookmarks in disposable profiles. This is separate from preview CEF functionality and from release acceptance.

The [interleaved delay trial](chromium-delay.jsonl) used stock Arch Chromium with a concurrent browser source build on the same laptop. Each variant completed 30 fresh profiles and 30 restarts with two verified hidden form receipts per launch. The control kept the CEF 300 ms minimum from first target discovery. The other variant waited only for the existing navigation and render checks. Both requested the same 1×1 surface capture. Medians and nearest-rank p95 are in milliseconds.

| Stage | Control median | Frame median | Control p95 | Frame p95 |
| --- | ---: | ---: | ---: | ---: |
| Fresh | 792.5 | 770 | 1025 | 1138 |
| Restart | 784.5 | 774 | 1251 | 1055 |
| Subsequent | 44.5 | 43 | 84 | 89 |

The fixed delay overlaps other startup work. Removing it in the Chromium experiment did not save 300 ms. Fresh-profile tail latency was higher without it. Repeat on the linked downstream with an idle host before setting a performance target. The CEF path is unchanged.

### Subsequent same-site navigation

The [path trial](chromium-path.jsonl) alternates two variants over 30 pairs of fresh starts and restarts per variant on stock Arch Chromium during a local build. The second form changes the path from /form to /confirm. Both variants keep the surface request and omit the startup delay. The control navigates through about:blank and waits 34 ms. The direct variant goes straight to the requested document. All 120 launches completed both hidden form receipts with trusted input and kept the foreground page visible. Each restart verified localStorage and cookie continuity.

| Subsequent form, ms | Median | Nearest-rank p95 |
| --- | ---: | ---: |
| Intermediate blank page | 128 | 162 |
| Direct | 52.5 | 82 |

Reproduce with COMPARE_PATH=1 ROUNDS=30 and the absolute control binary passed to chromium/check.sh. The full Chromium probe now defaults to direct navigation. CEF keeps its existing workaround. These figures cover a local fixture with a frame request, not network latency, a production task service or the linked downstream.

### History export baseline

Run `timeout 30 python3 tests/chromium_history.py` after building the downstream launcher. The stock Chromium control visits a loopback page with a Unicode title and closes cleanly. The launcher counts the URL without returning its address in the inventory, exports the summary, refuses to overwrite an existing destination and preserves the source database byte for byte. A separate SQLite fixture checks hidden and local file exclusions and an empty JSON array. This does not test history import or open-tab migration.

### Task tab ownership experiment

The [Rust tab controller](../chromium/task_tab.rs) creates a hidden target and keeps its session across transfers. It suspends agent dispatch before activation. Returning to the original page alone does not release the task. The explicit return operation waits for the task tab to become hidden before allowing more agent calls. Failed attachment closes only the newly created target. Loss of the target does not grant control back.

The [stock Chromium 159 control](chromium-handoff.jsonl) ran 100 alternating handoffs across two background targets on an isolated Wayland output during a concurrent build. Each iteration checked that the selected task rejected a write, that the other task could still take a snapshot, and that agent close and reload calls stayed blocked after switching back to the original foreground tab. Explicit handback restored access to the same page marker. All 100 cycles passed. Activation to document visibility took 5.533 ms median, 9.936 ms nearest-rank p95 and 15.707 ms maximum. This measures a CDP visibility signal. It excludes screen presentation and human response time.

Run `ROUNDS=3 chromium/check.sh /usr/lib/chromium/chromium` for the control. The check runs 100 cycles on the first fresh launch only. Run without the executable argument for the downstream build. The experiment drives the return action programmatically. Native task buttons, takeover during navigation, client reconnect, crash recovery and the full waitForControl contract still need downstream validation.

### Concurrent task reads and explicit return

The [Rust pipe](../chromium/pipe.rs) sends each snapshot stage to up to four independent task sessions before waiting for replies. It restores request order, checks document IDs around the text read and rejects the whole batch when a target is under human control. Input dispatch remains sequential. A client can wait on a per-handoff condition variable on its own thread. A timeout leaves ownership unchanged. An explicit return after the tab is hidden wakes all current waiters. Dropping the controller cancels outstanding waits. Every subsequent agent call still checks current ownership.

[Two stock Chromium trials](chromium-reads.jsonl) each alternated the order of 100 paired reads of four different hidden markers. The median for all four snapshots dropped from 2.284 to 0.725 ms and nearest-rank p95 from 4.697 to 1.720 ms. Batching won 195 of 200 pairs. The second trial also checked the wait condition before and after each of 100 explicit returns across two tabs. All passed. These are controller tests on tiny local pages. The installed browser and JS client do not yet use this downstream controller.

### Tab scaling and recovery

Run `chromium/resources.sh /usr/lib/chromium/chromium` for the control or omit the path for the locally built browser. This needs Sway and system Python with psutil. The local packaging check also saves the downstream run to `$OMA_BUILD_ROOT/tabs-downstream.jsonl` after packaging. For a smoke test only, set `OMA_IDLE_SECONDS=1`.

The [stock control](chromium-tabs.jsonl) used Chromium 159 on private Wayland during a concurrent build. Each tab contained one button. Each sample followed 60 seconds of idle time. Each multi-tab stage activated 100 targets in rotation and measured time to visible document state over CDP. The original tab then stayed visible through 50 single reads, 200 sequential reads and 200 pipelined reads of hidden tabs. A visibility change or a mismatched marker fails the run.

| Tabs | Processes | PSS MiB | Switch median ms | Switch p95 ms |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 10 | 361 | — | — |
| 8 | 17 | 449 | 4.665 | 7.169 |
| 32 | 41 | 632 | 3.493 | 6.017 |
| 1 after closing 31 | 10 | 417 | — | — |

The process count returned to baseline and PSS fell by 215 MiB. The remaining 56 MiB above initial PSS warrants repeated cycles before drawing conclusions about retention. CPU seconds sum surviving processes at each sample. They exclude exited renderers. The virtual compositor logged a transient GPU command buffer failure, so this run cannot establish hardware presentation speed. Repeat on the linked downstream and on representative sites.

### Saved task recovery

The experimental [task controller](../chromium/tasks.rs) saves a label, a web URL and ownership per task in `omaspaces-tasks-v1.json` under the selected Chromium user data directory. One controller owns each profile. Changes replace the previous file by rename. Opening the list does not create tabs. An explicit resume opens a background page once, then reuses that tab. A pending human handoff stays unloaded until an explicit user-side open. Returning control saves the current URL and ownership before waking waiters. A failed write leaves the agent paused.

The launcher exposes the read-only `tasks` command. The controller and scripted handoff actions run in the full Chromium probe. The JS client now has a separate multi-page recovery test below. Native task controls remain open. Recovery reloads a URL via GET at an explicit checkpoint. It does not replay inputs, restore unsaved forms, preserve the JS heap, or recover an arbitrary interrupted transaction. The test covers clean restarts with a disposable profile.

Run `ROUNDS=30 chromium/check.sh /usr/lib/chromium/chromium` for the control or omit the binary argument for the downstream. Each pair changes the first task URL using the history API, checkpoints it, hands the second task to the user and closes Chromium. The launcher checks ownership and an unused profile. On restart the probe verifies zero task pages before resume, one after two agent requests, the checkpoint marker and the original foreground tab. It then explicitly opens the pending task, checks that the agent remains blocked until handback, finishes both tasks and checks the empty list.

The [standalone launcher trial](chromium-task-list.jsonl) measured 100 invocations per size with synthetic saved records. Median time including process startup and JSON output was 0.858 ms for two labels and 2.389 ms for 1,000 labels. Nearest-rank p95 was 1.265 and 3.093 ms respectively. Run `python3 tests/chromium_tasks.py` to repeat.

[Stock Chromium 159 results](chromium-resume.jsonl) cover 30 successful pairs on private Wayland during a local build. The task measurements begin after the browser is running and the two form checks have finished. Times include reading the expected page marker for resumed and attached tasks. The first form includes process launch.

| Operation | Median ms | Nearest-rank p95 ms |
| --- | ---: | ---: |
| Read two task records in process | 0.0275 | 0.043 |
| Resume saved page | 28.5830 | 45.803 |
| Reuse attached page | 0.4715 | 1.607 |
| First form on fresh profile | 772.5000 | 938.000 |
| First form on restart | 767.0000 | 905.000 |
| Subsequent form | 42.0000 | 61.000 |

### JavaScript client with full Chromium

The [agent adapter](../chromium/agent.rs) runs in both the [foreground launcher](../chromium/README.md#foreground-agent-controller) and the isolated Chromium probe. The test uses two independent Node processes running the normal [JS client](../src/agent.mjs) against one Rust controller and one browser. The first client opens a task with two named pages, locates an input by accessibility reference, enters Unicode text and confirms a trusted click on the hidden page. Handoff suspends the whole task, including reads of the second page and closing the task. The harness explicitly simulates the user returning control. The next client finds the same task by name, verifies its original receipt and closes it. This first exercise keeps the controller alive. The restart exercise below replaces both the controller and the browser.

Use `await task.snapshots(['notes', 'p1'])` for one to four page labels. Results follow label order. The Chromium test transport batches the reads in Rust. Other clients use individual snapshot requests. A missing page fails the group.

[Stock Chromium 159 samples](chromium-js.jsonl) cover 50 pairs in alternating order on two small local pages during a concurrent build. Median JS request time fell from 0.844 ms for two sequential calls to 0.470 ms for a batch. Nearest-rank p95 was 1.874 and 1.519 ms respectively. The batch was faster in 47 pairs. Timings include the local socket and page reads, excluding Node startup and navigation. Repeat with `ROUNDS=3 chromium/check.sh /usr/lib/chromium/chromium`. The client check runs on the first launch.

### Durable JavaScript tasks

The [reconnect exercise](../tests/chromium_reconnect.mjs) runs the existing Node client against the Rust Chromium adapter on a private Wayland output. A fresh client creates a durable two-page task, a separate task handed to a person and a temporary task. After a clean browser restart a new client lists the two saved tasks, rejects reattachment to the pending handoff and attaches to the other task. The harness verifies that only the requested notes page was opened, then explicitly simulates the user opening and returning the pending task. Another client reads both pages in the requested order, checks selective finish and clears both tasks. The offline launcher verifies the records between launches and checks that another profile remains empty.

- Use `createTaskSpace(name, {durable: true})` to opt in. Each profile has one controller. Multi-page checkpoints live in `omaspaces-spaces-v1.json` alongside the earlier single-page store. The launcher lists both formats without printing URLs.
- After restart call `listTaskSpaces()` for current IDs. IDs are local to the controller. Use `reattachTaskSpace(spaceId)` for a detached space with no pending handoff. Listing and attaching require no browser commands. Reading a page loads it on demand. A new goto skips loading the old address.
- `pendingHandoff` identifies the page awaiting a person. The JS client cannot authorize its own return. A scripted user-side action drives the check. The desktop controls remain open work.
- `finish({keep: ['notes']})` retains only that page in the task. An unknown label rejects the request before closing any tabs. An empty keep list removes the task.
- Checkpoints cover successful explicit navigation, handoff and return. A website changing its own address between checkpoints, unsent forms, page memory and interrupted writes are outside this clean-restart test.

Run `OMA_JS_REPEAT=1 ROUNDS=30 chromium/check.sh /usr/lib/chromium/chromium` to exercise the JS path on every pair. The regular check includes it on the first pair only. Omit the browser argument for the local downstream.

[30 profile pairs on stock Chromium 159.0.8154.58](chromium-js-resume.jsonl) completed while the downstream compiled locally. Times start inside an already running Node client with the restarted browser and controller ready. The first read includes creating a hidden tab and loading a loopback page. Raw samples are in microseconds. The table uses milliseconds and nearest-rank p95.

| Operation | Median | p95 |
| --- | ---: | ---: |
| Reattach task | 0.3525 | 1.256 |
| First notes snapshot | 24.9505 | 64.651 |
| Repeat notes snapshot | 1.1110 | 6.551 |

### Whole-process task latency

The [native command client](../chromium/client.rs) skips palette loading, browser setup and Node startup. It connects to the same foreground controller as the embedded JS client. A pending control wait uses one open request until explicit return or timeout. Returning another task leaves that request pending. The launcher test exercises this with two simultaneous handoffs.

[30 paired samples](chromium-task-cli.jsonl) on system Chromium 159.0.8154.58 under private Wayland, with a concurrent local Chromium build. Each measurement starts before spawning the client and ends after reading its JSON output and process exit. Both clients read the same hidden local receipt after a trusted click. Order alternates each round. The JS script calls `useTaskSpace` before reading. The native command goes straight to the snapshot operation, which also checks ownership. This measures the two user workflows, including different request counts. The browser stays warm. Timings are not representative of a new navigation or a long-running Node session.

| Command | Median ms | p95 ms |
| --- | ---: | ---: |
| Native task snapshot | 1.8465 | 2.331 |
| Node script with task lookup and snapshot | 27.8980 | 31.598 |

Run `OMA_CLI_ROUNDS=30 ROUNDS=3 chromium/check.sh /usr/lib/chromium/chromium` for the control. Omit the browser argument for the downstream build. The [test](../tests/chromium_cli.py) records microseconds. The table uses nearest-rank p95.

### Saved tab selection

[Launcher commands](../chromium/README.md#selective-tab-import) support the latest saved session in a closed source profile. The [reader](../chromium/session.rs) follows the SNSS v3 framing, initial state marker, window membership, tab positions, navigation updates, selected entry, pruning and closure records in Chromium 159.0.8154.58 under `components/sessions/core`. Only the selected HTTP or HTTPS address of each regular-window tab is eligible. Missing selected entries are skipped. The reader rejects unsupported versions including encrypted v5, incomplete framing and obsolete pruning records. It never falls back to an older file on a failed read.

The destination is a durable task with lazy pages. Reopening a URL performs a new navigation. This does not transfer site storage, form state, login state, tab groups, pinned status or the original window layout. The native Settings selection UI and Google Chrome compatibility still need separate tests.

The [controller check](../tests/chromium_controller.py) used a real session written by stock Chromium on private Wayland. The source contained three open web pages plus closed tabs and a blank page. The preview identified the three current URLs. A stale selection failed without creating a task. Repeated selection produced two unique pages. The local server received zero requests on import and one for the requested page. After another browser restart, reimport returned the detached task, attachment made no requests and reading its second page requested only that URL. The source files stayed byte-identical.

[30 samples per size](chromium-session-preview.jsonl) cover the standalone launcher process through JSON output. The [synthetic test](../tests/chromium_sessions.py) uses five navigation records per tab. The browser build ran concurrently. These measure preview cost only.

| Saved tabs | Median ms | p95 ms |
| ---: | ---: | ---: |
| 8 | 0.8945 | 1.247 |
| 1,000 | 2.9445 | 3.705 |

### Four-task reads

The Chromium launcher accepts `task read 12 p1 17 form` and the JS client
accepts `await snapshotTaskPages([[12, "p1"], [17, "form"]])`. Each call
returns one to four text snapshots in request order. The controller checks
every task and page before loading a deferred tab. An unknown page, a detached
task or a task under human control rejects the group.

[30 paired samples in microseconds](chromium-four-tasks.jsonl) from
[the CLI test](../tests/chromium_cli.py) on stock Chromium 159.0.8154.58
with the downstream build running concurrently. Each pair alternates which
path runs first. Both read the same four warm local pages from four tasks and
include process startup and JSON decoding. The single call won all 30 pairs.

| Method | Median ms | p95 ms |
| --- | ---: | ---: |
| Four sequential CLI calls | 5.984 | 9.396 |
| One grouped CLI call | 1.5795 | 2.658 |

Reproduce with `OMA_MULTI_ROUNDS=30 ROUNDS=2 chromium/check.sh /usr/lib/chromium/chromium`.
These timings exclude navigation and do not predict cold startup or page load time.

### Cooperative extension preferences

The installation preview now distinguishes missing and mismatched manifest
versions. Separately, an [opt-in adapter](../chromium/extension-preferences.mjs)
lets a cooperating extension migrate declared settings through its own
`chrome.storage.local` API. The [two-profile test](../tests/chromium_preferences.py)
runs a disposable unpacked extension, transfers a packet, exercises both
conflict policies, restarts Chromium and verifies undo after a later edit.
Run `python3 tests/chromium_preferences.py` with `OMA_CHROMIUM_BIN` set to the
browser executable. This passed on stock Chromium 159.0.8154.58. The [options panel](../chromium/preference-picker.mjs) provides a file
transfer flow for participating extensions. The [MV3 UI test](../tests/chromium_preferences_ui.mjs)
downloads a real packet, checks that undeclared values stay out, imports a
subset, preserves an existing value, undoes the import, explicitly replaces a
conflict and verifies the result in a new browser process. The UI test passed
on stock Chromium 159. This does not cover arbitrary third-party extensions,
IndexedDB or signed-in sessions.

### Session format and URL export

The [status command](../chromium/README.md#selective-tab-import) checks up
to eight bytes from the newest file across both session directories in
Chromium 159.0.8154.58. The encrypted directory wins timestamp ties.
The [regression test](../tests/chromium_sessions.py) places a synthetic v5
header in `Sessions_Encrypted` alongside an older v3 record in `Sessions`.
The reader reports the encrypted format and rejects direct import.
It does not decrypt the session.

A [user-provided URL list](../chromium/README.md#import-a-text-export)
uses the same selection and lazy task flow. In one local run on stock Chromium
159, submitting three entries through the CLI and reading the first page
took 26.382 ms with a running controller. The duplicate collapsed and the
second page stayed unloaded. A changed selected URL rejected the entire
request before task creation. This measures a local fixture, excluding time
to export or choose URLs.

### Tab picker performance

[12 paired runs](chromium-picker.jsonl) compared the picker at `a2233f0`
with pagination on stock headless Chromium 159.0.8154.58 during a local build.
Each version warmed up once. Order alternated and each operation forced layout
through the document height. The filter interval includes counting checkbox
nodes and searching for `/1999` among 2,000 synthetic URLs. These measurements
exclude browser startup, file parsing and physical display latency.

| Median | Previous | Paginated |
| --- | ---: | ---: |
| Mount through layout | 46.60 ms | 1.50 ms |
| Filter through layout | 10.95 ms | 0.50 ms |
| Initial checkbox count | 2,000 | 50 |

The [picker tests](../tests/chromium_tab_picker.mjs) cover keyboard navigation,
filtering, selections across pages and download order. Native Settings
integration and downstream verification remain open.

### Profile transfer preview

The [offline view](../chromium/README.md#profile-transfer-preview) shares the
tab picker with standalone selection. A separate [extension component](../chromium/extension-picker.mjs)
shows names of missing store extensions only. Apps, themes, shared modules,
managed and unpacked items, unnamed records and existing installations are
excluded. Use `inspect-extension-data` for version and storage conflicts. The [integration test](../tests/chromium_migration.mjs) uses
synthetic profiles in both languages at 360 CSS pixels, checks a v5 session,
an account bookmark count, explicit URL selection, store destinations and zero
page requests. Run with `OMA_PICKER_TEST=1` and Playwright available to Node.
The chooser and report read the theme at launch. They do not monitor changes.

### Lazy import resource check

Run `OMA_LAZY_TEST=1 OMA_CHROMIUM_BIN=/usr/lib/chromium/chromium tests/headless.sh`
with Sway and psutil available after building the release launcher.
The [test](../tests/chromium_lazy.py) uses a virtual Wayland output,
a local fixture and four tasks of 250 distinct addresses each.

[One stock Chromium 159 run](chromium-lazy.jsonl) recorded 306 MiB of browser
process tree PSS before import and 307 MiB after it. Import took 11.813 ms
and issued zero fixture requests. Reading one deferred page per task in a
single call took 239.673 ms including navigation, issued four requests and
raised PSS to 355 MiB. Finishing all tasks returned the process count from
16 to 12 with 313 MiB PSS. PSS is rounded and varies with shared mappings.
CPU seconds cover processes alive at each sample. This is a functional
baseline during compilation, not a steady-state memory or latency guarantee.

### Extension queue

[Ego Lite onboarding](https://www.egolite.ai/document/en/docs/quick-start)
advertises working extensions after import. It does not specify how the
browser reinstalls them. The [direct chooser](../chromium/README.md#extension-queue)
passes selected IDs to the launcher through a disposable browser pipe.
The offline preview also supports saving a selection. Both paths recheck
the source and destination before launching the named profile. The
[chooser integration test](../tests/chromium_chooser.py) exercises the real
browser UI with synthetic profiles, then records the destination arguments.
A separate virtual Wayland keyboard run with Zenity and stock Chromium 159
verified the destination directory and store URL with external resolution
blocked. Live installation remains open.

The [native Settings handler](../chromium/profile_import.cc.inc) launches the
source chooser from a regular named profile. It performs file checks and
process startup off the UI thread. The handler compiled independently with
the Chromium 159 build flags. The Settings proxy test covers duplicate clicks,
failure and retry. The initial downstream build predates this action. Its
exact earlier template is reported separately by the Settings test. After
rebuilding, verify the row and its click on a disposable named profile.
Confirm the destination and cancel without opening store tabs. A second
Chromium profile within the same root must not route to Default. An offline
[launcher test](../tests/chromium_reinstall.py) opens a real stock Chromium
target in an isolated profile, verifies the store URL and checks that opening
a page does not mark the extension installed. Resume and completion use
synthetic destination records. Status reflects saved preferences, not an
extension health check.

The [Linux startup patch](../chromium/reinstall_patch.py) calls Chromium's
WebstoreInstallWithPrompt for one extension at a time. It checks the active
profile and live registry, rejects apps, themes and shared modules, and
stops on cancellation, failure or window loss. A later invocation recomputes
the missing entries. The Chromium 159 installer and startup translation
units compiled independently with the downstream Ninja flags. Linking and
live store acceptance remain open. Verify two store extensions, cancel the
second prompt, restart, resume only the missing item, then confirm both
extensions actually run and no prompts repeat. Check source-disabled items
separately. No automatic migration of disabled state or local storage is claimed.


### Settings and preferences integration control

A two-round stock Chromium 159.0.8154.58 check on isolated Wayland while
compiling the browser returned the following task times in milliseconds.
The first task includes browser startup. The warm task reuses that process.

| Round | Fresh first | Fresh warm | Restart first | Restart warm |
|---|---:|---:|---:|---:|
| 1 | 1327 | 105 | 1147 | 74 |
| 2 | 1167 | 82 | 1159 | 70 |

Across 100 handoffs, median activation was 7.219 ms and p95 was 10.810 ms.
Both fresh first tasks exceeded the one-second target. One warm task
exceeded 100 ms. These are smoke results during a concurrent build.
Use the separate 30-pair benchmark on the final browser for acceptance.
