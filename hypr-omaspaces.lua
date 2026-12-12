-- Keep background pages at desktop width even when all eight Spaces are busy.
hl.layout.register("omaspaces", {
  recalculate = function(ctx)
    local area = ctx.area
    local width = math.floor(math.min(1600, area.w, area.h * 16 / 9))
    local height = math.floor(width * 9 / 16)
    local box = { x = area.x + math.floor((area.w - width) / 2),
                  y = area.y + math.floor((area.h - height) / 2), w = width, h = height }
    for _, target in ipairs(ctx.targets) do target:place(box) end
  end,
})
hl.workspace_rule({ workspace = "special:omaspaces", layout = "lua:omaspaces" })
o.window({ class = "^OmaSpacesChrome$" }, {
  workspace = "special:omaspaces silent",
  no_initial_focus = true,
  focus_on_activate = false,
  render_unfocused = true,
})
o.window({ class = "^omaspaces-panel$" }, {
  float = true,
  center = true,
})

-- A new picker opens before focus changes. Reusing the existing picker or
-- leaving the Alt+S layer can put the browser one step back in focus history.
local function center_picker(panel)
  if not panel or panel.class ~= "omaspaces-panel" or not panel.floating then return end
  local browser = hl.get_active_window()
  if not browser or browser.address == panel.address then browser = hl.get_last_window() end
  local monitor = panel.monitor
  if not browser or browser.class ~= "OmaSpacesChrome" or not browser.mapped or browser.hidden
    or not monitor or not browser.monitor or browser.monitor.id ~= monitor.id
    or not panel.workspace or not browser.workspace or browser.workspace.id ~= panel.workspace.id then return end

  -- Window coordinates and reserved edges are logical. Output modes are physical.
  local width = math.floor(monitor.width / monitor.scale)
  local height = math.floor(monitor.height / monitor.scale)
  if (monitor.transform or 0) % 2 == 1 then width, height = height, width end
  local r = monitor.reserved or {}
  local function fit(center, size, low, high)
    return math.max(low, math.min(math.floor(center - size / 2), high - size))
  end
  local at, bounds, size = browser.at, browser.size, panel.size
  local x = fit(at.x + bounds.x / 2, size.x, monitor.x + (r.left or 0), monitor.x + width - (r.right or 0))
  local y = fit(at.y + bounds.y / 2, size.y, monitor.y + (r.top or 0), monitor.y + height - (r.bottom or 0))
  if panel.at.x ~= x or panel.at.y ~= y then
    hl.dispatch(hl.dsp.window.move({ window = panel, x = x, y = y, relative = false }))
  end
end
hl.on("window.open", center_picker)
hl.on("window.active", center_picker)

-- Launch the transient picker in its own scope, as in Omarchy Tiny.
o.bind("SUPER + ALT + B", "OmaSpaces",
  "systemd-run --user --scope --slice=app-graphical.slice --collect --quiet --same-dir -- omaspaces panel")
o.bind("SUPER + ALT + R", "OmaSpaces: return to agent", "omaspaces return-active")
hl.layer_rule({ match = { namespace = "^omaspaces-switch$" }, no_anim = true })
hl.layer_rule({ match = { namespace = "^omaspaces-grid$" }, blur = true, no_anim = true })

-- Alt+S belongs to the browser switcher only while its Chrome is focused.
local overview = hl.bind("ALT + S",
  hl.dsp.exec_cmd("omarchy-shell omaspaces.browser cycle || omaspaces panel"),
  { description = "OmaSpaces: switch" })
local function update_shortcut()
  local win = hl.get_active_window()
  overview:set_enabled(win ~= nil and win.class == "OmaSpacesChrome")
end
hl.on("window.active", update_shortcut)
update_shortcut()
