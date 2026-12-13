# OmaSpaces

OmaSpaces is an experimental browser for Omarchy. Open a regular tab, let a script work in a separate tab and take that tab over from the toolbar. Rust runs the executable and tracks control of each task. Qt 6 WebEngine embeds Chromium in the window. Node runs optional agent scripts.

This preview supports one running window per named profile, one page per task and local scripts. Use synthetic data. The [project plan](docs/PLAN.md) tracks what remains before daily use. The [engine decision](docs/ENGINES.md) covers the separate Rust CEF experiment.

## Run on Arch with Hyprland

Install Rust, a C++20 compiler, pkgconf, qt6-base, qt6-wayland integration for your Qt version, qt6-webengine and desktop-file-utils. Use Node 22 or later for scripting. Build from the repository root.

```sh
cargo build --release --locked
./target/release/omaspaces https://example.org
```

Use Ctrl+L for the address bar, Ctrl+T for a new tab and Ctrl+W to close a tab. The default profile is `personal`. Set `OMASPACES_PROFILE=demo` in both terminals for a separate persistent profile. A new profile starts empty. Other browsers' sessions stay separate.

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

Select **Return to agent** to resume. The tab stays under human control on timeout. See the [skill](skills/omaspaces/SKILL.md) for reuse from another command.

On a clean installation, run `./install.sh` to install the executable and desktop entry under `~/.local`. The installer leaves existing Chrome controllers in place and exits if it finds the old panel or widget. Finish active tasks before retiring an older setup. The preview does not register itself as the default browser.

## Evidence and history

Run `cargo test --locked` and the [Wayland test](docs/RESULTS.md). The [archived Chrome integration](archive/chrome-0.8.1/README.md) contains the original sources, tests, installers, website and measurements at [687df54](https://github.com/8b49-studio/omaspaces/tree/687df54a485b1b14cad4c83c6eb018295d1f0564). Treat its installation instructions as historical. The active build uses no Chrome panel, compositor plugin, Electron or Ego runtime.
