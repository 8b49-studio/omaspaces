# OmaSpaces

OmaSpaces is an experimental browser for Omarchy. Open a regular tab, let a script work in a separate tab and take that tab over from the toolbar. Rust runs the executable and tracks control of each task. The same Rust application hosts Chromium through CEF Views on Wayland. Node runs optional agent scripts.

This preview supports one running window per named profile, multiple labeled pages per task, optional recovery after restart and local scripts. Use synthetic data. The [project plan](docs/PLAN.md) tracks what remains before daily use. The [engine decision](docs/ENGINES.md) explains why this build uses CEF.

## Run on Arch with Hyprland

Use x86_64 Arch with Rust, the matching system `cef` 158.0.7 package, Python 3 and desktop-file-utils. Use Node 22 or later for scripting. Build from the repository root.

```sh
cargo build --release --locked
./target/release/omaspaces https://example.org
```

Use Ctrl+L for the address bar, Ctrl+T for a new tab and Ctrl+W to close a tab. Ctrl+Tab and Ctrl+Shift+Tab cycle through tabs. Ctrl+Shift+R switches control of the current task. The default profile is `personal`. Set `OMASPACES_PROFILE=demo` in both terminals for a separate persistent profile. A new profile starts empty. Other browsers' sessions stay separate.

### Omarchy appearance

The tab strip shows a profile indicator on the right, numbered regular tabs and a diamond for agent tabs. The highlighted control shows who owns the current task. **Agent · Take** gives you control. **You · Return** hands it back. The layout reduces the number of visible tabs as the window narrows. Use the chevrons to reach hidden tabs.

The native toolbar and local new-tab landscape follow `$XDG_STATE_HOME/omarchy/current/theme/colors.toml` (default base `~/.local/state`). The browser checks the palette every two seconds and uses the system monospace family. There is no theme hook to install. New tabs load no remote assets. Submitting a search in either field sends the query to DuckDuckGo. Use an explicit HTTP or HTTPS URL for local services.

### Agent example

Leave the window open. In a second terminal run the following commands.

```sh
./target/release/omaspaces skill
./target/release/omaspaces nodejs <<'JS'
const task = await createTaskSpace("Example")
console.log(task.spaceId)
const page = task.page("p1")
await page.goto("https://example.org")
console.log(await page.snapshot())
await task.handOff()
await task.waitForControl({timeout: 300000})
console.log(await page.snapshot())
await task.finish({keep: []})
JS
```

Select **You · Return** to resume. The tab stays under human control on timeout. See the [skill](skills/omaspaces/SKILL.md) for reuse from another command.

On a clean installation, run `./install.sh` to install both executables, notices and desktop entry under `~/.local`. The installer leaves existing Chrome controllers in place and exits if it finds the old panel or widget. Finish active tasks before retiring an older setup. The preview does not register itself as the default browser.

See [packaging and rollback](packaging/README.md). CEF stores data under `$XDG_DATA_HOME/OmaSpaces/cef/<profile>` (default base `~/.local/share`). The earlier Qt profile stays separate.

## Evidence and history

Run `node --test tests/agent.test.mjs` and the [Wayland test](docs/RESULTS.md). The [archived Chrome integration](archive/chrome-0.8.1/README.md) contains the original sources, tests, installers, website and measurements at [687df54](https://github.com/8b49-studio/omaspaces/tree/687df54a485b1b14cad4c83c6eb018295d1f0564). Treat its installation instructions as historical. The active build uses no Chrome panel, compositor plugin, Electron or Ego runtime.
