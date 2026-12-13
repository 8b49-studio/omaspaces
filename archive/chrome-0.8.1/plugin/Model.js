.pragma library

// Who holds a Space, in the order the tooltip lists them.
var KINDS = ["waiting", "agent", "human", "kept"]

// The counts `omaspaces summary` prints, or null for anything else: a failed
// run prints nothing, and no status is not the same as no Spaces.
function parseSummary(raw) {
  var text = String(raw || "")
  if (text.length > 256) return null
  var data
  try { data = JSON.parse(text) } catch (e) { return null }
  if (!data || typeof data !== "object" || Array.isArray(data)) return null
  var counts = {}
  for (var i = 0; i < KINDS.length; i++) {
    var count = data[KINDS[i]]
    if (typeof count !== "number" || !isFinite(count) || count < 0 || Math.floor(count) !== count) return null
    counts[KINDS[i]] = Math.min(count, 999)
  }
  return counts
}

function total(counts) {
  return counts ? counts.waiting + counts.agent + counts.human + counts.kept : 0
}

function controlAction(entry) {
    if (!entry || !entry.addresses?.length) return ""
    if (entry.state === "human") return "return-visible"
    if (entry.state === "agent" || entry.state === "waiting") return "take-visible"
    return ""
}

// Keep the gear and counter in place while the control button changes.
// The layer uses local output coordinates. Hyprland clients are desktop-relative.
function switchBounds(host) {
  const width = 72 + (controlAction(host?.entry) ? (host.width >= 580 ? 154 : 94) : 0)
  return { x: host ? host.x + host.width - width - 6 : 0, y: host ? host.y + 2 : 0, width, height: 36 }
}

function obscuresSwitch(client, bounds, monitor) {
  const x = client.at[0] - monitor.x, y = client.at[1] - monitor.y
  return x < bounds.x + bounds.width && x + client.size[0] > bounds.x
    && y < bounds.y + bounds.height && y + client.size[1] > bounds.y
}

// IDs and revisions come from the host, never from a browser title.
function roster(raw) {
    if (!raw || raw.length > 65536) return []
    var list
    try { list = JSON.parse(raw) } catch (e) { return [] }
    if (!Array.isArray(list) || list.length > 8) return []
    var processes = {}, addresses = {}, ids = {}
    for (var entry of list) {
        if (!entry || typeof entry.id !== "string" || !/^[1-9][0-9]*$/.test(entry.id)
            || typeof entry.revision !== "string" || !entry.revision || entry.revision.includes("\0")
            || typeof entry.name !== "string" || typeof entry.profileName !== "string"
            || KINDS.indexOf(entry.state) < 0 || !Number.isInteger(entry.pid) || entry.pid <= 0
            || !Number.isInteger(entry.tabs) || entry.tabs < 0 || typeof entry.pinned !== "boolean"
            || ids[entry.id]) return []
        // A legacy host could identify one Space by process alone. Never
        // mix that fallback with other Spaces in the same Chrome process.
        var legacy = entry.addresses === undefined
        if (processes[entry.pid] && (legacy || processes[entry.pid].addresses === undefined)) return []
        if (!legacy) {
            if (!Array.isArray(entry.addresses)) return []
            for (var address of entry.addresses) {
                if (typeof address !== "string" || !/^0x[1-9a-f][0-9a-f]{0,15}$/.test(address)
                    || addresses[address]) return []
                addresses[address] = true
            }
        }
        processes[entry.pid] = entry
        ids[entry.id] = true
    }
    return list
}

function belongs(win, entry) {
    return !!win && !!entry && win.mapped && win.pid === entry.pid && win.class === "OmaSpacesChrome"
        && (entry.addresses === undefined || entry.addresses.includes(win.address))
}

function shown(win, entry, monitor, workspace) {
    return belongs(win, entry) && !win.hidden && !win.fullscreen && workspace > 0
        && win.workspace && win.workspace.id === workspace && win.monitor === monitor
        && (entry.state === "human" || entry.state === "kept" || !!controlAction(entry))
        && win.size[0] >= 340 && win.size[1] >= 240
}
