# Native test record

On 13 December 2026 the release build ran on Omarchy 4.6, Hyprland 0.57.2, Qt WebEngine 6.140.0 and native Wayland. Run from the repository root with Node, Python 3, jq and agent-desktop available, and with AT-SPI enabled in the current desktop session.

```sh
cargo build --release --locked
ROUNDS=5 python3 tests/wayland.py
OMASPACES_BIN="$(command -v omaspaces)" python3 tests/wayland.py
```

[The test](../tests/wayland.py) uses a loopback HTTP server, random profile names and temporary data directories. It opens a silent workspace and targets only the test process. Each round starts a new profile, completes two tasks, closes the window through Hyprland and reopens the same profile at the same origin. It checks both the exact persistent cookie and localStorage value before the next write. A returned receipt requires a trusted input event. A separate client checks handoff refusal and timeout. It creates and finishes an independent task during the wait, clicks the actual toolbar button through accessibility, reads the original receipt and verifies that the finished handle no longer works.

The [ten rows](wayland-results.jsonl) alternate fresh profiles and restarted profiles. Five fresh launches had a median of 1459 ms, five restarts 1432 ms and ten warm tasks 175.5 ms. All 20 receipts passed. The foreground window matched at the two sample points in each run. A separate pair using the installed executable passed at 1419/167 and 1351/160 ms. These are small local samples. No claim about transient focus changes, live accounts or network sites follows from them.

The first timer covers compositor dispatch, process and engine startup, socket discovery, Node startup, navigation, text snapshot, click, receipt verification and client exit. Warm time starts at the next Node client with the browser and tab alive. OS caches are warm. Handoff, test setup and teardown are outside the timers. The [older benchmark](../archive/chrome-0.8.1/BENCHMARK.md) used an accessibility tree, field input and a different launch path. Its numbers cannot establish a speedup here.

An initially hidden Qt tab reported a zero-sized viewport. Stacking the views with the selected tab on top gave background documents a viewport. A second navigation could still lose a click immediately after loadFinished. Waiting for two animation frames in an isolated JavaScript world passed the repeated receipt check without a fixed 200 ms delay. Stacked views may consume extra resources and require the multi-tab measurements in the plan.
