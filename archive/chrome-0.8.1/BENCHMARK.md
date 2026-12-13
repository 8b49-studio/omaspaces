# Browser CLI latency on Omarchy

On 12 December 2026, the median time for a second local form in an existing OmaSpaces session was 249 ms. The same task took 219 ms in the local Cairn build and 33 ms in agent-browser. OmaSpaces and agent-browser took about the same time to start from scratch. Use the existing Space for successive steps when profile and task boundaries allow it.

## Results

Each cell gives the median and the observed range in milliseconds, rounded to the nearest millisecond. Six fresh sessions per tool produced 72 verified form submissions in the final series. The [individual measurements](tests/compare-results.json) retain tenths of a millisecond. Smaller values are better.

| Tool | First task, fresh process and profile | Next task, same tab | CLI calls per task, first / next |
|---|---:|---:|---:|
| agent-browser 0.45.0 | 1159 (1118–1236) | 33 (31–34) | 1 / 1 |
| Browser Harness 0.1.16 | 677 (671–1112) | 120 (112–124) | 1 / 1 |
| Cairn 2.1.0, local background patch | 668 (650–715) | 219 (216–226) | 1 / 1 |
| **OmaSpaces 0.3.0** | **1171 (1156–1182)** | **249 (215–266)** | **1 / 1** |
| playwright-cli 0.1.26 | 1633 (1614–1662) | 814 (797–854) | 2 / 1 |
| Chrome DevTools CLI 1.16.0 | 1703 (1701–1889) | 931 (912–951) | 5 / 4 |

This measures the CLI paths below on one local form. [Ego Lite's Real-World Bench](https://github.com/citrolabs/ego-lite#benchmarks) uses 31 live tasks, a model driving each tool and a judge. This short run cannot establish model cost, success on other websites, or the end-to-end speedup in that benchmark.

The warm difference between OmaSpaces and Cairn is small and varied. In a preliminary series, warm medians were 217 and 231 ms, respectively. That series exposed one Browser Harness failure when clicking coordinates to focus the field. We switched to its built-in `fill_input`, verified eight pairs, then reran **all six** tools in the final series. The cold-start difference between OmaSpaces and Cairn persisted.

## Where time went

The first request reached the local server after a median 1054 ms for OmaSpaces and 491 ms for Cairn. On reuse it took 125 and 119 ms, respectively. The main difference on startup comes before the page loads.

In a separate six-pair check, starting the host with `nodejs -e 'await listTaskSpaces()'` took 635 ms for OmaSpaces and 449 ms for Cairn. Creating a Space and completing the form in a second CLI process took 732 and 334 ms. This check adds a CLI invocation, so these numbers should not be added to the main table. With zero, one and two disposable Spaces, the Chrome main process counts were 1, 2 and 3 for OmaSpaces and 1, 1 and 1 for Cairn. Both had zero, one and two mapped windows. OmaSpaces pays for the separate Chrome process and data directory of each Space. Deferring the initial windowless browser is worth investigating.

## Method

Omarchy 4.6, Hyprland 0.57.2, Ryzen 9 7940HS, RTX 4070 Laptop, Google Chrome Stable 159.0.8154.58 headed on Wayland, automatic GPU mode, Node.js 26.15.0 for the two Cairn builds. Both use [the same upstream commit](https://github.com/tomato991/cairn-browser/tree/207fcc7d9043d3fe917c7d5317a64d6ce7a2d0a7). The baseline includes the local background patch. OmaSpaces adds its desktop controller and separate browser instances.

Each trial started a new browser and tool session. The next task used a new CLI process with the same session and tab. Both opened a new uncached URL on loopback, read the accessibility tree, filled a field, clicked a button and read the tree again. A random receipt appeared only for a trusted click and the expected value. The harness required one GET, the original heading and button, and the receipt in the output. The timer covered process startup through CLI exit, including browser startup and attachment on the first task. Installation, teardown, the loopback server and desktop checks were outside the timer. OS disk caches remained warm. The starting tool rotated on each round.

OmaSpaces used `omaspaces run ego-browser nodejs`, Cairn used `cairn nodejs`. Both started Chrome internally over a pipe. The other tools attached to their own fresh Chrome over loopback CDP. The harness launched those windows with the OmaSpaces class for the same Hyprland parking rule. We used agent-browser batch, Browser Harness Python with tab focus emulation, Playwright run-code and the [Chrome DevTools CLI](https://github.com/ChromeDevTools/chrome-devtools-mcp/blob/main/docs/cli.md) commands for navigation, snapshot, fill and click with a snapshot. CLI process counts differ. The measurements include those costs. All 36 pairs ended with parked windows and the original foreground address. The separate live test also monitors intermediate focus events for OmaSpaces.

## Native Ego Lite on Studio

A separate check on an Apple M4 Max running macOS 27.3, Ego Lite 0.6.4.33, Chromium 158.0.8127.89 and Node 26.13.0 passed 7 of 7 forms. The application was already running. A new Space and its first form took 488.297 ms. Six further invocations in that Space took 294.916, 329.002, 320.670, 347.295, 338.821 and 365.329 ms, with a median of 333.911 ms. Timing was local to the Mac and excluded SSH. Different hardware, browser versions and startup conditions prevent attributing the difference to the port.

## Repeat

Use an active Hyprland session with the OmaSpaces rules installed. For the full set, install the local patched Cairn with its own parking rule, agent-browser, playwright-cli, browser-harness and the `chrome-devtools` executable from `chrome-devtools-mcp`. The latter runs a private CLI session. No agent MCP configuration is required. Run from this directory.

```bash
python3 -B tests/compare.py > /var/tmp/omaspaces-results.json
python3 -B tests/compare.py --rounds 6 --tools omaspaces agent-browser
```

The test uses disposable state directories and session IDs. It writes JSON to stdout and progress and medians to stderr. Check errors and the parked and focus flags before interpreting results.
