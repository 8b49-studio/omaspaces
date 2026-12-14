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
