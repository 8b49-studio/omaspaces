# OmaSpaces project plan

For daily browser use, see the [full Chromium feasibility study](CHROMIUM.md). The installed preview still uses CEF.

The user should browse normally, see which tab an agent controls, take over for an interaction and return the same document without losing progress. Keep the desktop window native on Wayland. Use a single warm engine for tasks on the same profile. No companion Chrome surface is part of the design.

## Product direction

Ego Lite remains the primary reference for profile isolation, Spaces, agent handoff and browser settings. Keep the desktop integration native to Omarchy. Use BrowserOS Neo as a reference for vertical tabs, especially how the sidebar works alongside the page in a narrow window.

* **Profiles.** Make the active profile visible when choosing a Space or starting a task. Keep browsing data and settings separate across profiles. Support [selective import and export](CHROMIUM.md#profile-transfer) from Settings even after first launch. Google Sync is out of scope.
* **Agent settings.** Group controls for activity effects, cursor visibility, idle cursor motion and the running task indicator in browser settings. Keep task ownership visible with animations off. Give on-device AI a separate setting.
* **Vertical tabs.** Check that users can identify the active tab and the tab under agent control, switch tabs and collapse the sidebar without losing their place. Keep the existing horizontal layout available.

## Full Chromium delivery plan

Build the browser and Arch packages locally on the target machine. Keep compilation out of GitHub Actions. Retain the CEF preview and its data until the downstream passes the release checks. Record which executable each test uses.

| Stage | Acceptance criteria |
| --- | --- |
| 01 · Full Chromium | Build the branded browser and Rust launcher, verify isolated profiles, Wayland identity, downloads, popups and URL forwarding, then install the tested package alongside CEF. |
| 02 · Omarchy interface | Follow system theme changes across the toolbar, address bar, tabs and new tab page. Verify horizontal, vertical and compact layouts, agent ownership and focus at laptop scale. |
| 03 · Profiles and extensions | Support selective transfer in Settings after onboarding. Verify bookmarks, history, session URLs, store and local extensions, duplicate handling and isolation. Test manual website login separately. |
| 04 · Agent tasks | Bind task labels to native tabs. Test background input, accessibility references, durable resume, cancellation, visible ownership and 100 handoffs across two tasks. |
| 05 · Desktop integration | After native tasks work, connect Waybar, shortcuts, quick switching and notifications. Keep optional local AI controls separate. |
| 06 · Performance throughout | Run 30 fresh/restart pairs. Target cold startup under 1 s, subsequent local tasks under 100 ms and p95 switching under 100 ms. Measure CPU, memory and idle recovery at 1, 8 and 32 tabs with up to four concurrent tasks. |
| 07 · Release readiness | Complete a week of daily use, rebuild on another stable version, verify upgrades and rollback with data intact, then complete the final security review before a default browser change. |

Performance work runs alongside stages 01–05. Track progress against [the downstream checks](CHROMIUM.md#gates-before-switching-the-default). Keep manual account and daily-use results separate from automated fixture tests.

## Available now in the CEF preview

The preview opens a regular browser window with navigation, keyboard and toolbar tab switching and a profile per process. A script creates a separate task tab and can use it again from another command. The toolbar indicates ownership and lets a person take or return control. The [test record](RESULTS.md) covers synthetic pages, clean restarts, renderer recovery and input timing.

| Operation | Preview contract |
| --- | --- |
| skill, nodejs | Choose the executable on the current host. The local compatibility form `omaspaces run ego-browser nodejs` dispatches internally. |
| profiles() | Reports only the configured profile. No discovery, import or account verification. |
| createTaskSpace(name, {profileId}), useTaskSpace(id) | Starts with p1. A new label opens on goto. Optional durable tasks appear in listTaskSpaces after restart with new IDs. Call reattachTaskSpace first. |
| goto, snapshot, ax, fill, click, waitForSelector | Navigate, read text or the accessibility tree, edit, click and wait. Fill and click accept CSS or a current tree reference. A returned click confirms dispatch. Verify the effect on the page. |
| handOff(), waitForControl({timeout, interval}) | A human uses the toolbar to return control. Timeout rejects. A separate task can run while waiting. |
| finish({keep}) | An empty array closes the task. A nonempty list retains those labels. |

On Omarchy select `omaspaces`. On a Mac with Ego Lite select `ego-browser`. Read the chosen executable's skill first, then pipe the shared script subset to its nodejs command. Keep selection in the project or session environment. Never change the global Ego command. Profiles, page handles, OS dialogs and localhost belong to the selected host. The two clients have different snapshot and element APIs. Cross-host script parity needs the contract suite below.

## Release criteria

The M1–M5 list below records the earlier CEF preview contract. Use its tests as the baseline for the seven full-browser stages above.

The milestones below define the acceptance tests. The active engine is CEF. See [measured status and remaining gaps](RESULTS.md) before treating a milestone as complete.

The numbers below are proposed targets. Run release builds on the same host, with a fixed local origin and identical pages. Record versions, power mode, display scale, failures and raw samples. Alternate candidates across at least 30 runs per configuration. Report median and p95 separately for successful and failed tasks.

1. **M1. Choose the release engine.** Port the same two-tab fixture to Rust CEF Views with a persistent request context and stable application ID. Require native Wayland, a trusted background click, no foreground change during the task, correct scale at 100% and 150%, clipboard, IME and accurate input after resize. Verify 30/30 clean restarts for both cookie and localStorage and no cross-profile leakage. A real user must confirm sign-in on representative supported sites before adoption. Stop if a provider rejects the embedded browser. Resolve the Arch package build without relying on the probe workaround. If CEF misses a gate, retain Qt and record which gate failed.
2. **M2. Match the agent workload.** Add accessibility snapshots with stable references, field entry, document generations, multiple labels and task listing. Drop stale results after navigation. Replay the archived local form with the same GET count, text entry, trusted click and unique receipt. Target median under 1200 ms from fresh process launch to receipt and under 200 ms for the next CLI task. Split launch, first request, render readiness and client overhead before optimizing. Test a warm Rust client against a new Node process. Do not retry clicks automatically.
3. **M3. Make ownership and recovery predictable.** Exercise 100 alternating handoffs across two tasks, including user takeover during navigation, cancellation, timeout, tab close and a new client after handback. Require zero actions from an agent under human control and no unrelated task stalled. Measure toolbar activation to usable document and return click to successful fresh snapshot, p95 under 250 ms on loopback. Persist task metadata separately from cookies, restore durable tabs lazily and exclude disposable tasks. After restart or renderer loss require explicit reattachment and reject old handles. Verify 30 cycles with no duplicate actions.
4. **M4. Keep switching fast.** Measure 1, 8 and 32 open tabs with one active task, then four concurrent tasks. Sample the full browser process tree's proportional memory, CPU time, process count and GPU memory after 60 seconds idle and during a fixed workload. Capture switch-to-first-frame p95 under 100 ms for warm tabs. After closing 31 tabs, target memory within 20% of the single-tab baseline after one minute. Compare stacked views with suspending idle tabs. Preserve the active task's viewport and avoid waking all tabs.
5. **M5. Ship a usable desktop package.** Add single-instance URL forwarding, downloads, popup handling, restore UX and keyboard navigation. Test a clean Arch install, upgrade, rollback and removal without touching profiles or default browser settings. Validate third-party notices and reproducible packages. Run the same script contract on each supported host with an explicitly chosen profile. Keep the release decision separate from this preview.

The CEF preview milestones exclude profile import and export, changes to existing system protections and any claim of full Ego or Chrome compatibility.
