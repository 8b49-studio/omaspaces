# <img src="panel/share/omaspaces-panel.svg" alt="" width="44" height="44"> OmaSpaces

[8B49 Studio](https://8b49.cc) · [OmaSpaces website](https://omaspaces.8b49.cc) · [Source and issues](https://github.com/8b49-studio/omaspaces) · [Build the site](site/README.md)

Let an agent work in Chrome while you work on your desktop. When it needs help, open the Omarchy bar icon, finish the step in its actual browser, then hand the selected tab back. The picker disappears when you open a Space.

![Eight Chrome Spaces with sample pages on Omarchy](overview.png)

Click the counter in the upper right of an OmaSpaces Chrome window or press **Alt + S**. The small badge counts requests for help. Use the arrow keys or **S** to select a Space, then press **Enter**. Press **Esc** to dismiss the overview.

Hover over a preview to pin a Space for the session, show it alongside the current Space, or close it after confirmation. A pin sorts the Space first and keeps a visible window on screen when you switch. Stopping the host closes pinned Spaces too. The overview uses the Omarchy bar plugin.

![OmaSpaces picker showing four example tasks](preview.png)

## First handoff

From an Omarchy session with OmaSpaces installed, run this in a terminal.

```bash
omaspaces run ego-browser nodejs <<'JS'
const task = await taskSpace("First handoff")
await task.page("p1").goto("https://example.org")
await task.handOff()
const { resumed } = await task.waitForControl({timeout: 300000})
if (resumed) {
  console.log("Back with the agent", task.userPage()?.label)
  await task.finish({keep: []})
}
JS
```

A notification and a count on the optional bar widget tell you a Space is waiting. The agent has to request help with `handOff()`. There is no login detection. The desktop notification and widget leave out task names, page titles and URLs.

To keep watching, select the tab you want the agent to use and click **Hand to agent** beside the gear in the tab strip (**Hand back** in narrow windows). A soft highlight moves across the tabs while the agent has control, even between commands. Click **Take control** to pause the agent before typing or clicking in Chrome. It takes an explicit handback to resume.

| Key | Action |
| --- | --- |
| Super + Alt + B | Open or focus the picker |
| ↑ / ↓ then Enter or Space | Take control or show a Space you already hold |
| Super + Alt + R in Chrome | Hand back the active Space and hide its windows |
| R in the picker | Hand back the selected Space and keep it in the background |
| W in the picker or overview | Open the selected Space alongside the current one |
| Ctrl + , in the picker | Manage profiles, import data and open Chrome settings |
| N or the + tile | Choose a profile and open a Space |
| F2 in the picker | Rename the selected Space on the desktop |
| Delete | Close a Space after confirmation |
| ? / Esc | Show help / dismiss |

Switching Spaces parks the previous unpinned Chrome windows and leaves control with you. A script waiting for control resumes only after a handback. For a new agent turn, pass the numeric Space ID to `await takeOverTaskSpace(id)`. A Space kept with `finish({keep: ["p1"]})` stays under your control until closed or explicitly reclaimed with `claimTaskSpace(id)`. Closing its last window ends a Space.

## Installation

This preview targets Omarchy 4.6 with Lua Hyprland and Google Chrome Stable on x86_64.

### Arch packages

[Build the packages locally](packaging/README.md) and install either `omaspaces` or `omaspaces-bin`. Both provide the same application. Pacman installs the system files. Each desktop user can then enable the shortcuts and overview.

```bash
omaspaces-setup --check --with-bar
omaspaces-setup --with-bar
```

The first command checks for conflicts. The second updates your Hyprland configuration and Omarchy bar. Omit `--with-bar` from both commands to skip the bar and overview. Repeat setup after upgrades to refresh your desktop integration. See the [migration notes](packaging/README.md#switching-from-installsh) before switching from a local installation.

### Per-user source install

Build as the desktop user. Have Google Chrome Stable at `/usr/bin/google-chrome-stable`, Node.js at `/usr/bin/node` (22 or later), npm, curl, tar, patch, Rust 1.89 or later, Cargo, CMake, a C++17 compiler, a C compiler (`cc`), libsecret with headers (`pkg-config libsecret-1`), Qt 6 (Quick Controls, Network, SVG, Test, DBus and Wayland), jq, Python 3, polkit with a desktop authentication agent, libnotify and desktop-file-utils available. Include `~/.local/bin` in the desktop PATH. Internet access is needed for the pinned Cairn source and locked npm and Cargo dependencies.

```bash
./install.sh --with-bar
omaspaces --version
omaspaces list
```

Omit `--with-bar` to skip the widget. Installation runs tests, places binaries and app resources in `~/.local`, includes `~/.config/hypr/omaspaces.lua` in Hyprland's Lua config, then reloads Hyprland. It checks for shortcut conflicts first. The optional [bar widget](plugin/README.md) sits next to Agents when available. Updating changed plugin files restarts the Omarchy shell. Run `./bar.sh remove` to remove the managed widget only.

On initial installation or policy changes, the installer uses `sudo` to install the data and session import actions in `/usr/share/polkit-1/actions/`. Close the picker before upgrading. An unchanged browser runtime allows a live update. If the installer detects a runtime change, review `omaspaces list` and finish your work before stopping the host. **`omaspaces stop` ends all Spaces, including kept tabs.** Persistent profile data stays on disk. Run the installer again to upgrade.

## Profiles and agent tools

The [OmaSpaces skill](skills/omaspaces/SKILL.md) is optional. To use it in another project, copy the `skills/omaspaces` directory into that project's `.agents/skills/` for Codex or `.claude/skills/` for Claude Code. Invoke it explicitly when you want the local desktop browser. It works in an existing session without changing your default browser.

Click the gear beside the counter, press **Ctrl + ,** in the picker or run `omaspaces settings`. Create a profile, rename it with **F2** or set the default. **Chrome settings** opens a separate Space on the selected profile. The CLI equivalents are `omaspaces profile NAME`, `omaspaces profile-rename ID NAME`, `omaspaces profile-default ID` and `omaspaces chrome-settings ID`.

Choose **Import data → Files** to create a new profile from [Chrome bookmark HTML](https://support.google.com/chrome/answer/96816?hl=en) or [Google Takeout](https://takeout.google.com/) history. Extract `History.json` or `BrowserHistory.json` from the Chrome folder first. The importer looks for the [Browser History array](https://developers.google.com/data-portability/schema-reference/chrome). Select one file or both, up to 128 MiB each. Enter a new profile name, click **Import…** and confirm in the system dialog. The summary shows bookmark, visit and skipped entry counts. The importer keeps folders, toolbar bookmarks and visit times. It skips encrypted entries, sensitive links and non-HTTP(S) URLs. An invalid file or canceled confirmation leaves existing profiles intact and creates no partial profile.

The CLI accepts `omaspaces import-files "New profile" "bookmarks.html" "History.json"`. Use `""` for either file to skip it.

Choose **Import data → Browser** to create a fresh profile from Google Chrome, Chromium, Microsoft Edge, Brave, Vivaldi, Opera or Helium. Select the source profile, destination name and categories. Confirm in the system polkit dialog. Bookmarks retain their folders. History omits page titles and referrers. If history is busy, close the source browser and retry. The importer skips sensitive links such as sign-in URLs. Reinstall extensions using the saved Chrome Web Store links. Passwords and extension data are never imported. Without **Sign-in sessions**, cookies stay in the source browser too, so sign in again on each site. Canceling authorization creates no profile.

**Email hint for sign-in** is optional and off by default. It appears when the source profile has a valid account email. You can import just this hint. In OmaSpaces settings, select the imported profile and click **Show sign-in email**. Use **Copy** to paste it yourself. A profile change or focus loss hides the hint. The panel keeps it out of the CLI, agent listings and web forms. Clipboard history may retain a copied address.

**Sign-in sessions** is optional and off by default. It imports persistent, unexpired cookies, including HttpOnly cookies, and keeps their SameSite setting. Session-only, expired, partitioned and undecryptable cookies are skipped and counted. Consent takes an administrator password in the system polkit dialog, which on a single-user Omarchy machine is your login and `sudo` password. When you also select other data, this one prompt covers the whole import. The source browser can stay open and is not modified. After the prompt the system may ask you to unlock the login keyring. If the keyring declines access, unlock it and retry. **Every Space on the new profile, including agents, can use the imported sessions and act as you on those sites.** Use a dedicated profile without imported sessions when agents should not share your accounts.

The polkit prompt keeps an agent from using this option by accident. A Linux keyring does not tie its entries to one application, so a program running under your account can read the Chrome key without OmaSpaces.

`omaspaces import-sources` lists source profiles and their available data, including a `cookies` flag. Run `omaspaces import-profile ID "New profile" bookmarks,cookies` to import from the CLI. The kinds are `bookmarks`, `history`, `extensions`, `emailHint` and `cookies`.

**New space** selects the default persistent profile. On first use, create a profile or import one. The picker assigns the first free name in the sequence Space 1, Space 2, and so on. In a terminal, use `omaspaces new` for a temporary Space, `omaspaces new "" work` for the work profile, and `omaspaces rename ID "Report"` to change its desktop label. Scripts keep the original task name and numeric ID. Sign in yourself. OmaSpaces uses private Chrome data directories and imports cookies from your personal browser only when you select **Sign-in sessions** in a browser import. Up to eight Spaces can run concurrently, including on the same profile. Create another Space with the same profile, select the first Space and press **W** to see both. They share sign-ins, sign-outs and site data. Use separate profiles for separate accounts. Each window has its own tabs, handoff and lifetime.

Run `omaspaces run codex` or `omaspaces run claude` to put the bundled `ego-browser` adapter on PATH for just that process and its children. Tools that hardcode a different binary path need to invoke `omaspaces run ego-browser` explicitly. Run `omaspaces run ego-browser skill` for the JS API. Get the profile ID from `await profiles()`, then use `await taskSpace("Release notes", {profileId: "work"})` with that ID.

## How it works

The Rust controller and Qt Quick picker show one Space at a time by default. Each profile has one headed Google Chrome process, with a separate window for each Space. Temporary Spaces each get their own process. Hyprland keeps background windows on `special:omaspaces`. Switching is local and keeps the pages loaded. Separate processes cost memory. The UI follows the desktop theme, font size and language (English, Polish and Danish). The bar and picker watch a state file. There is no recurring status poll.

The JS host uses a Chrome DevTools pipe and a private Unix socket. It trusts processes running as your user. Use a dedicated profile with only the accounts your agent needs. The profile folders and other state live in `${XDG_STATE_HOME:-$HOME/.local/state}/omaspaces`. A browser extension, a user-wide Chrome policy and an Electron shell are unnecessary.

## Graphics

The small Qt picker uses software rendering by default. Launch `QT_QUICK_BACKEND=rhi omaspaces panel` with the picker closed to try the Qt hardware backend.

Chrome chooses its own renderer in the default `auto` mode. Run `omaspaces graphics` to see the configured mode and the renderer, compositor, rasterization, WebGL and video decode status reported by each open Space. The command starts no browser. To test a graphics issue in Chrome, finish your Spaces, stop the host and run `omaspaces graphics off`. The next start adds `--disable-gpu` to these browser instances. WebGL can become unavailable. To restore normal behavior, stop the host after finishing your work and run `omaspaces graphics auto`. The choice persists for this installation only.

## Verification

See the [local benchmark and reproduction steps](BENCHMARK.md) for first and repeat tasks with OmaSpaces, Cairn and four other browser CLIs.

Run `python3 -I -B tests/test_profile_import.py` for synthetic import tests with a simulated authorization response. With Chrome and pdftotext installed, set `OMASPACES_TEST_CHROME_RENDER=1` to check the imported items in Chrome's bookmarks and history views. Run `lua plugin/tests/geometry.test.lua` for window alignment.

Run `cargo test --locked`, `panel/bin/test -V`, `node --test plugin/tests/*.cjs` and `plugin/tests/widget.test.sh`. The latter runs an offscreen Quickshell with synthetic counters. The screenshots above use example tasks.

After installation, run `python3 tests/live.py` on an active Hyprland desktop with Python 3 and dbus-monitor. Leave focus alone during the test. It uses disposable profiles and loopback pages, opens Chrome during simulated human actions and checks focus, same-profile windows, test session persistence, profile isolation, tab selection, handback and restart. It does not test real account sign-in, MFA, crash recovery or the full range of third-party agent skills.

Run `python3 tests/live.py --graphics off` to repeat the integration test without browser acceleration. Run `python3 -B tests/graphics.py` for four trials per mode. It measures the first command through a trusted click and snapshot, then times three PNG captures and checks that a WebGL context can be created. Both commands use private temporary directories and preserve your graphics setting.

## Credits

[MIT license](LICENSE). The picker builds on the Omarchy app templates. Linux browser discovery is adapted from [T3 Code](https://github.com/pingdotgg/t3code/blob/b3afee694827628648dc7e9f069d60f63a960403/apps/desktop/src/preview/BrowserImport/Sources.ts) under the [MIT license](LICENSE.t3code), and sign-in session import from its [browser import](https://github.com/pingdotgg/t3code/tree/95372bc39c21ea1c35b6787b385f5e38b99dc4f6/apps/desktop/src/preview/BrowserImport) and [keyring helper](https://github.com/pingdotgg/t3code/blob/95372bc39c21ea1c35b6787b385f5e38b99dc4f6/native/browser-secret/main.c). The build applies two patches to [Cairn](https://github.com/tomato991/cairn-browser/tree/207fcc7d9043d3fe917c7d5317a64d6ce7a2d0a7), which supports the Ego browser API. See [Cairn license](LICENSE.cairn) and [notices](NOTICE.cairn). This is an independent project. Chrome is installed separately.
