-- Exercise the installed Lua hooks without a running compositor.
local listeners, active, last, picker_rule, move = {}
local function noop() end
hl = {
  layout = { register = noop }, workspace_rule = noop, layer_rule = noop,
  bind = function() return { set_enabled = noop } end,
  on = function(event, listener)
    listeners[event] = listeners[event] or {}
    table.insert(listeners[event], listener)
  end,
  get_active_window = function() return active end,
  get_last_window = function() return last end,
  dsp = { exec_cmd = noop, window = { move = function(args) return args end } },
  dispatch = function(args) move = args end,
}
o = {
  bind = noop,
  window = function(match, rule)
    if match.class == "^omaspaces-panel$" then picker_rule = rule end
  end,
}
dofile((arg[0]:match("^(.*[/])") or "") .. "../../hypr-omaspaces.lua")
assert(picker_rule.float and picker_rule.center and not picker_rule.move, "center the fallback on the monitor")

local monitor = { id = 2, x = -1600, y = 120, width = 2400, height = 1500, scale = 1.5,
                  reserved = { top = 36, left = 20, right = 10, bottom = 8 } }
local function window(address, x)
  return { class = "OmaSpacesChrome", address = address, monitor = monitor, workspace = { id = 7 },
           at = { x = x, y = 200 }, size = { x = 760, y = 800 }, mapped = true }
end
local left, right, panel = window("0x1", -1560), window("0x2", -780), window("0x3", -1030)
panel.class, panel.floating, panel.size = "omaspaces-panel", true, { x = 460, y = 496 }

local function check(event, current, previous, x, y)
  active, last, move = current, previous, nil
  for _, listener in ipairs(listeners[event]) do listener(panel) end
  if x then
    assert(move and move.window == panel and move.relative == false, "move only the picker in absolute coordinates")
    assert(move.x == x and move.y == y, ("expected %s,%s, got %s,%s"):format(x, y, move.x, move.y))
  else
    assert(not move, "keep the monitor default or an already centered picker")
  end
end

check("window.open", right, left, -630, 352)
check("window.open", nil, left, -1410, 352) -- exclusive Alt+S layer
check("window.active", panel, right, -630, 352) -- existing picker
check("window.open", nil, nil)
check("window.open", { class = "terminal" }, right)
right.hidden = true
check("window.open", right, left)
right.hidden, right.workspace.id = false, 8
check("window.open", right, left)
right.workspace.id, right.monitor = 7, { id = 3 }
check("window.open", right, left)
right.monitor = monitor
right.at, right.size = { x = -200, y = 120 }, { x = 200, y = 360 }
check("window.open", right, left, -470, 156)
monitor.transform = 1
right.at = { x = -800, y = 1360 }
check("window.open", right, left, -1070, 1216)
panel.at = { x = -1070, y = 1216 }
check("window.active", panel, right)
print("OmaSpaces picker geometry OK")
