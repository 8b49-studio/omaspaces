# Native test record

The December 14 preview uses Rust, CEF 158.0.7, cef-rs 158.1.1 and Node 26 on x86_64 Omarchy. Measurements use release binaries, the performance power profile, warm OS caches and disposable data. Times are milliseconds. p95 uses nearest rank. The fixtures are local, with no account login.

## Omarchy toolbar build on the laptop

The installed browser ran on a 2560×1600 internal panel at 160% under Hyprland. The main preview window occupied 800×974 logical pixels. The [visible switch test](omarchy-visible.jsonl) checked a page pixel after each of 32 keyboard switches between two warm tabs. Median was 71 ms and p95 was 98 ms, with a maximum of 107 ms. This includes process launch, focus checks, 25 ms of key pacing and screen capture. Two handoffs reached the expected pixels in 80 and 31 ms. Returning control through the shortcut and reading the document took 49 and 61 ms. This small handoff sample does not establish a p95. A separate disposable window changed from a dark to a light palette. Both the toolbar and new-tab pixels changed without relaunching the process.

The [visible startup run](omarchy-hypr.jsonl) used 30 pairs with a separate preview window open. The first receipt took 512.5 ms median and 556 ms p95. After restart and reattachment it took 688 and 738 ms. Subsequent tasks took 53 and 59 ms. All 120 trusted receipts passed with cookie and localStorage checks. The foreground address differed in the first window and matched in the other 59. This test cannot attribute the focus change. The [archived workload](omarchy-replay.jsonl) passed 30 more pairs at 511/542 ms on launch and 137/149 ms warm. Visible tests wait for window discovery before issuing commands. Timings are not directly comparable to silent-workspace runs.

A separate [resource run](omarchy-resources.jsonl) on private Sway used the themed new tab before the final toolbar layout changes. PSS after 60 seconds at 1, 8 and 32 tabs was 265, 390 and 609 MiB. Closing 31 tabs returned the process count from 40 to 9 and PSS to 308 MiB (+16%). The available DRM counters reported 4904 KiB VRAM and 6148 KiB GTT throughout. These are per-client allocations exposed through fdinfo, not total physical GPU usage. No explicit suspension comparison was made.

For the visible checks set `LAPTOP_OUTPUT` to the internal connector and `OMASPACES_BIN` to the installed executable. Run `python3 tests/wayland.py` with `ROUNDS=30`, repeat with `REPLAY=1`, then run once with `CHECK_THEME=1` and replay disabled. For `python3 tests/visible.py`, use a dedicated focused `preview` profile with one new tab, no tasks and its browser PID in `PREVIEW_PID`. Leave the keyboard untouched while it runs.

## Earlier preview measurements

### M1 and M2 — startup and input

[Native Hyprland samples](cef-hyprland.jsonl) alternate new and restarted profiles. In 30 pairs the first task took 472 median and 494 p95 on fresh profiles. Restart including reattachment and checking the saved second page took 471 and 500. The 60 subsequent tasks took 62 and 73. The foreground address matched before and after the background workload in all 60 windows. Intermediate focus events were not recorded. All 120 receipts required a trusted click and the correct unique input. The test resolved the field through its AX reference, checked persistent cookies and localStorage and rejected task IDs from the previous process. The window had the omaspaces app ID and ran without XWayland.

[Archived form replay](cef-replay.jsonl) used the original Form and Trial.execute from the archived script. Each pair used the same tab, a new Node client per call, one matching GET per task and the original Wroclaw 42 input. All 60 pairs returned both unique receipts. Median and p95 to CLI exit were 479 and 494 on launch and 132.5 and 141 for the next task. Median socket discovery was 203 and the first request reached the server at 259. On the second task it arrived at 99. These figures include compositor dispatch on launch. The archived driver used AX for snapshot, while this client returns body text and exposes AX separately. The earlier Chrome measurements are historical context, not a simultaneous comparison.

For a separate 30-call sample on an already loaded document, a fresh Rust RPC client read text in 1.2 median and 1.7 p95. A new Node process with task lookup and the same snapshot took 25.8 and 29.6. This is a client comparison only.

A first click is held until 300 ms after window creation to allow initial Wayland resizing. This is a startup workaround. A warm click has no such delay. The archived path-changing form exposed a separate lost-input case after navigation. A successful CDP dispatch alone did not establish that the button received the event. Explicit agent navigation between different paths on the same HTTP origin now stages a blank document for at least 34 ms. This may add a history entry and briefly display a blank tab. Query, fragment and cross-origin changes take the direct path. There is no automatic replay of clicks.

### M3 — ownership and recovery

[Control samples](cef-controls.jsonl) start with 100 alternating handoffs on two tasks in an isolated Sway session. Median and p95 were 16 and 21 for request to acknowledgement. From launching the keyboard shortcut to reading the correct document through another handle they were 65 and 66. The shortcut test includes 55 ms of deliberate input pacing. The first interval measures acknowledgement, not presentation. All 100 actions attempted during human control were rejected. A separate task remained readable throughout. Other checks covered timeout, cancellation of a selector wait, a stale AX node, interruption during a pending network response and closing a handed-over tab. A separate single renderer termination in a disposable instance changed the task ID, required reattachment and recovered the sample page. Unsaved input and script continuations are outside recovery.

### M4 — tab and resource costs

The last 64 [control rows](cef-controls.jsonl) time Ctrl+Tab or Ctrl+Shift+Tab to a matching pixel on two warm solid-color tabs. This includes wtype, 25 ms of input pacing and grim capture. Median and p95 were 48 and 50 at 100% and 49 and 103 at 150%. The latter misses the 100 ms p95 target. Another run reached 119. A separate check resized the output and round-tripped Unicode text through the address bar and clipboard. These are headless Wayland checks, not physical HiDPI or IME acceptance.

[Resource samples](cef-resources.jsonl) came from the CEF preview after the tab close fix, before the final legacy navigation changes. The test used a blank regular tab and small data documents. After 60 seconds at each size, 1, 8 and 32 tabs used 333, 427 and 641 MiB of proportional memory across 9, 16 and 40 processes. One minute after closing 31 tabs, 9 processes remained at 386 MiB, 16% above baseline. A previous implementation left the renderers running. With 32 tabs, one worker read 50 snapshots in 19 ms and four workers read 200 in 25 ms over local sockets. CPU seconds sum the processes alive at each sample. Exited workers disappear from that sum. PSS varies when other processes share libraries. The test does not measure GPU memory or compare explicit tab suspension.

### M5 — packaging and scope

The real user install passed startup and restart at 484/68 and 467/65 ms for first/next tasks on a disposable profile. The installed archive replay passed at 483/129 ms. The two-profile test started a second process tree on the same origin, verified both cookie and localStorage isolation, and forwarded a URL through a second invocation. A temporary prefix exercised installation, upgrade, rollback and removal. Local Arch packages passed a repeat-build byte comparison and a fakeroot pacman install, upgrade, downgrade and removal in an empty root with dependency checks skipped. This leaves clean-machine dependency resolution open. CEF license files and a generated Rust dependency inventory were present. Distribution still needs a review of the complete notices.

Remaining release checks include representative logins by the user, physical IME and scale changes, download dialogs, popup workflows, long-running resource measurements and a cross-host contract run. The performance numbers do not establish parity with Ego or reliability on arbitrary websites.

## Reproduction

Run from the root of the matching checkout. The native test needs a running Hyprland session. The isolated suite requires Sway, wtype, grim, Python with Pillow and psutil. Run resource tests without other CEF workloads.

```sh
cargo build --locked --release
cargo test --locked --release
node --test tests/agent.test.mjs
ROUNDS=30 python3 tests/wayland.py
REPLAY=1 ROUNDS=30 python3 tests/wayland.py
tests/headless.sh
RESOURCES=1 tests/headless.sh
packaging/test.sh
packaging/arch.sh
```

## Previous Qt slice at [22229f2](https://github.com/8b49-studio/omaspaces/tree/22229f26daeb74a12fda7584ec8988de468cd29e)

Use the linked historical revision to reproduce this section. On 13 December 2026 the release build ran on Omarchy 4.6, Hyprland 0.57.2, Qt WebEngine 6.140.0 and native Wayland. Run from the repository root with Node, Python 3, jq and agent-desktop available, and with AT-SPI enabled in the current desktop session.

```sh
cargo build --release --locked
ROUNDS=5 python3 tests/wayland.py
OMASPACES_BIN="$(command -v omaspaces)" python3 tests/wayland.py
```

[The test](../tests/wayland.py) uses a loopback HTTP server, random profile names and temporary data directories. It opens a silent workspace and targets only the test process. Each round starts a new profile, completes two tasks, closes the window through Hyprland and reopens the same profile at the same origin. It checks both the exact persistent cookie and localStorage value before the next write. A returned receipt requires a trusted input event. A separate client checks handoff refusal and timeout. It creates and finishes an independent task during the wait, clicks the actual toolbar button through accessibility, reads the original receipt and verifies that the finished handle no longer works.

The [ten rows](wayland-results.jsonl) alternate fresh profiles and restarted profiles. Five fresh launches had a median of 1459 ms, five restarts 1432 ms and ten warm tasks 175.5 ms. All 20 receipts passed. The foreground window matched at the two sample points in each run. A separate pair using the installed executable passed at 1419/167 and 1351/160 ms. These are small local samples. No claim about transient focus changes, live accounts or network sites follows from them.

The first timer covers compositor dispatch, process and engine startup, socket discovery, Node startup, navigation, text snapshot, click, receipt verification and client exit. Warm time starts at the next Node client with the browser and tab alive. OS caches are warm. Handoff, test setup and teardown are outside the timers. The [older benchmark](../archive/chrome-0.8.1/BENCHMARK.md) used an accessibility tree, field input and a different launch path. Its numbers cannot establish a speedup here.

An initially hidden Qt tab reported a zero-sized viewport. Stacking the views with the selected tab on top gave background documents a viewport. A second navigation could still lose a click immediately after loadFinished. Waiting for two animation frames in an isolated JavaScript world passed the repeated receipt check without a fixed 200 ms delay. Stacked views may consume extra resources and require the multi-tab measurements in the plan.
