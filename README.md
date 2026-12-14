# OmaSpaces

The [full Chromium development build](chromium/README.md) has a separate source build, Rust launcher and profile root. Its [foreground controller](chromium/README.md#foreground-agent-controller) can serve multiple JavaScript clients in one browser session. The instructions below run the CEF preview.

OmaSpaces is an experimental browser for Omarchy. Open a regular tab, let a script work in a separate tab and take that tab over from the toolbar. Rust runs the executable and tracks control of each task. The same Rust application hosts Chromium through CEF Views on Wayland. Node runs optional agent scripts.

This preview supports one running window per named profile, multiple labeled pages per task, optional recovery after restart and local scripts. Use synthetic data. The [project plan](docs/PLAN.md) tracks what remains before daily use. The [engine decision](docs/ENGINES.md) explains why this build uses CEF.

The [product plan](docs/PLAN.md#product-direction) follows Ego Lite for profiles and agent workflows and BrowserOS Neo for vertical tabs. Profile import and export are planned for the full browser. The CEF preview supports neither operation.

## Run on Arch with Hyprland

Use x86_64 Arch with Rust, the matching system `cef` 158.0.7 package, Python 3 and desktop-file-utils. Use Node 22 or later for scripting. Build from the repository root.

```sh
cargo build --release --locked
./target/release/omaspaces https://example.org
```

Use Ctrl+L for the address bar, Ctrl+T for a new tab and Ctrl+W to close a tab. Ctrl+Tab and Ctrl+Shift+Tab cycle through tabs. Ctrl+Shift+R switches control of the current task. The default profile is `personal`. Set `OMASPACES_PROFILE=demo` in both terminals for a separate persistent profile. A new profile starts empty. Other browsers' sessions stay separate.

### Omarchy appearance

The tab strip shows a profile indicator on the right, numbered regular tabs and a diamond for agent tabs. The highlighted control shows who owns the current task. **Agent · Take** gives you control. **You · Return** hands it back. The layout reduces the number of visible tabs as the window narrows. Use the chevrons to reach hidden tabs.

The native toolbar and local new-tab landscape follow `$XDG_STATE_HOME/omarchy/current/theme/colors.toml` (default base `~/.local/state`). The browser checks the palette every two seconds and uses the system monospace family. There is no theme hook to install. New tabs load no remote assets. Submitting a search in either field sends the query to the selected provider (DuckDuckGo by default). Use an explicit HTTP or HTTPS URL for local services.

### Settings and tasks

Click the gear or profile badge, or press Ctrl+, to open settings. Ctrl+Shift+E switches between a left sidebar and a horizontal tab strip. Choose DuckDuckGo, Google or Bing for both search fields. Under **On startup**, select a new tab or save the current regular HTTP(S) page. An explicit launch URL takes precedence. These preferences stay in the local profile. Google Search does not connect a Google account or enable Chrome Sync.

Run these commands against a running profile. Set `OMASPACES_PROFILE` consistently in each terminal.

```sh
omaspaces settings
omaspaces tabs vertical
omaspaces tabs horizontal
id=$(omaspaces new "Research")
omaspaces rename "$id" "My reading list"
omaspaces list
omaspaces show "$id" p1
```

CLI-created tasks are durable and start under agent control. Renaming changes the display label, leaving script lookup intact. Use **Next waiting task**, Ctrl+Shift+B or `omaspaces waiting` to cycle through human-controlled tasks. Showing a task does not transfer control. `omaspaces focus` activates the existing window or launches the profile. On Hyprland these explicit commands can focus a window.

### Optional Omarchy bar widget

The [widget](plugin/omaspaces.tasks) follows one local profile. It reads a count from `$XDG_RUNTIME_DIR/omaspaces-PROFILE.waiting` on change. It runs no polling process. Click the indicator to show the next waiting task or open the profile when idle. After an abnormal browser exit the last count can remain until relaunch.

```sh
omarchy plugin validate plugin/omaspaces.tasks
cp -R plugin/omaspaces.tasks ~/.config/omarchy/plugins/
omarchy-shell shell rescanPlugins
omarchy plugin enable omaspaces.tasks --after omarchy.agents
omarchy bar set omaspaces.tasks profile personal
```

For an existing installation copy the contents into its existing folder. Disable with `omarchy plugin disable omaspaces.tasks`. The browser works independently of the widget.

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
