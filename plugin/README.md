# OmaSpaces bar widget

An Omarchy bar widget (`omaspaces.browser`) for [OmaSpaces](../README.md). It shows one icon:

| State | Icon |
|-------|------|
| No Space open, or the status cannot be read | Dimmed outline |
| An agent is at work, or you hold a Space | Outline in the bar's color |
| A Space is waiting for you | Filled, in the bar's urgent color, with the number waiting |

A left click opens the overview over a visible OmaSpaces window on that monitor. Otherwise it runs `omaspaces panel` to open or focus the picker. The tooltip names the shortcut and counts the Spaces by who holds them. It shows no Space names, profiles or pages. A vertical bar shows the color without the number.

The widget runs `omaspaces summary` when it starts and again each time `omaspaces` touches `desktop.changed` in its state folder. It has no polling timer and starts no daemon. Each monitor's bar reads on its own.

## Window overview

On each unlocked monitor the overlay follows one visible OmaSpaces window, preferring the focused one. The gear in the upper right opens **OmaSpaces settings** (`omaspaces settings`). Click the counter or press **Alt + S** to see all Spaces over the browser.

**Hand to agent** keeps Chrome visible. **Take control** pauses the agent or accepts its request for help. Handing back always requires a user action. The button shortens to **Hand back** or **Take over** in a narrow window. Kept Spaces have no transfer button.

The moving tint shows that the agent holds the Space, including time between commands. Reduced motion keeps the tint still. The overlay intercepts clicks only on the control area. Chrome still receives input elsewhere, so take control before interacting with the page. A crowded tab strip can extend beneath the buttons. The overlay hides in fullscreen and while the desktop is locked.

Each tile shows the Space name, profile, and status. Select a Space with the mouse or use the arrow keys and **Enter**. Press **W** or click the overlapping windows on a tile to open the Space alongside the current one. **R** returns the selected manual Space to its agent. The **+** tile opens the profile chooser. **Super + Alt + B** opens the list with rename controls.

Hyprland centers the picker over the active OmaSpaces browser on the same monitor and workspace, keeping the panel inside the usable screen area. With no matching browser, a new picker opens in the center of the monitor.

With any open Space, the widget reads `omaspaces overview`. It matches each Wayland window by Hyprland address, Chrome class and PID, so Spaces sharing a profile get independent previews. Older hosts that omit addresses require a unique PID per Space and lack the transfer button. No monitor capture or page title lookup is involved. The overview requests one frame per tile when it opens and discards the views when it closes. Use `"previews": false` for text-only tiles or `"chromeOverview": false` for the picker alone. The compositor must support window capture. The names remain available when it does not.

## Install

From the app folder run `./bar.sh install` after installing the CLI. The installer preserves existing placement. To remove an unchanged managed copy, run `./bar.sh remove`. For a manual installation copy the manifest, QML, JS and translations into `~/.config/omarchy/plugins/omaspaces.browser/`, then run

```bash
omarchy plugin validate ~/.config/omarchy/plugins/omaspaces.browser
omarchy bar put omaspaces.browser --section right
```

The plugin folder must hold real files: the shell rejects symlinks.

To take the icon off the bar while no Space is open, set `"hideWhenIdle": true` on the widget's entry in `~/.config/omarchy/shell.json`.

## Tests

```bash
node --test tests/model.test.cjs
lua tests/geometry.test.lua
tests/widget.test.sh [screenshot-folder]
```

`widget.test.sh` loads the widget in an offscreen Quickshell with a stand-in `omaspaces` and a private state folder. It opens no window and does not touch the running shell.
