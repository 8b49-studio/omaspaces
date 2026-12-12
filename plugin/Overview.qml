import QtQuick
import QtQuick.Controls
import Quickshell
import Quickshell.Io
import Quickshell.Hyprland
import Quickshell.Wayland
import qs.Commons as Commons
import "Model.js" as Model

// One controller per bar output. A closed overview has no preview surfaces.
Item {
  id: root
  readonly property var output: parent ? parent.output : null
  readonly property var monitor: output ? Hyprland.monitorFor(output) : null
  readonly property color ink: Commons.Color.foreground
  readonly property color paper: Commons.Color.background
  readonly property color accent: Commons.Color.accent
  readonly property color urgent: Qt.tint(Commons.Color.warning, Qt.alpha(ink, 0.32))
  readonly property bool focused: !!monitor && monitor === Hyprland.focusedMonitor
  readonly property string family: parent ? parent.typeface : ""
  property var entries: []
  property bool opened: false
  property int index: 0
  property string origin: ""
  property string confirmId: ""
  property string problem: ""
  property bool again: false

  function t(key) { return parent ? parent.labels.t("overview." + key) : "" }
  function openSettings() { Quickshell.execDetached(["omaspaces", "settings"]) }
  function refresh() {
    if (reader.running) again = true
    else reader.running = true
  }
  function dismiss() {
    opened = false
    confirmId = ""
    problem = ""
    origin = ""
  }
  function toggle() {
    if (opened) { dismiss(); return }
    if (!frame) return
    origin = frame.address
    index = Math.max(0, entries.findIndex(e => e.id === frame.entry.id))
    opened = true
    refresh()
  }
  function cycle() {
    if (!frame) Quickshell.execDetached(["omaspaces", "panel"])
    else if (!opened) toggle()
    else if (loader.item) loader.item.select((index + 1) % entries.length)
  }
  function act(entry, op) {
    if (!entry || command.running) return
    if (op === "close" && confirmId !== entry.id) { confirmId = entry.id; return }
    confirmId = ""
    problem = ""
    command.action = op
    command.command = ["omaspaces", op, entry.id, entry.revision]
    command.running = true
  }
  function choose(entry) {
    if (!entry) {
      if (entries.length >= 8) { problem = t("limit"); return }
      dismiss()
      Quickshell.execDetached(["omaspaces", "panel", "--new"])
    } else if (frame && entry.id === frame.entry.id) dismiss()
    else act(entry, entry.state === "agent" || entry.state === "waiting" ? "take" : "show")
  }

  readonly property var windows: Hyprland.toplevels.values
  function sourceFor(entry) {
    if (!opened || !parent || !parent.previews) return null
    let best = null
    for (const w of windows) {
      if (!Model.belongs(w.lastIpcObject, entry) || !w.wayland || w.wayland.appId !== "OmaSpacesChrome") continue
      if (!best || w.activated || w.address === origin) best = w
    }
    return best ? best.wayland : null
  }
  readonly property var frame: {
    if (!monitor || !output || !monitor.activeWorkspace) return null
    let best = null
    for (const w of windows) {
      const o = w.lastIpcObject
      if (!o || o.class !== "OmaSpacesChrome") continue
      const entry = entries.find(e => Model.shown(o, e, monitor.id, monitor.activeWorkspace.id))
      if (!entry) continue
      if (origin && origin !== w.address) continue
      const x = o.at[0] - monitor.x, y = o.at[1] - monitor.y
      const width = o.size[0], height = o.size[1]
      if (x < 0 || y < 0 || x + width > output.width + 1 || y + height > output.height + 1) continue
      if (o.floating && !w.activated && !opened) continue
      if (!best || w.activated || o.focusHistoryID < best.rank)
        best = { x, y, width, height, entry, address: w.address, rank: o.focusHistoryID }
    }
    if (!best) return null
    // Never draw over another floating window or a fullscreen client.
    const controls = Model.switchBounds(best)
    for (const other of windows) {
      const obj = other.lastIpcObject
      if (!obj || !obj.mapped || obj.hidden || !obj.workspace || obj.workspace.id !== monitor.activeWorkspace.id || other.address === best.address) continue
      if (obj.fullscreen) return null
      if (obj.floating && Model.obscuresSwitch(obj, controls, monitor)) return null
    }
    return best
  }
  onFrameChanged: if (!frame && opened) dismiss()
  onEntriesChanged: {
    if (index > entries.length) index = entries.length
    if (confirmId && !entries.some(e => e.id === confirmId)) confirmId = ""
  }
  Component.onCompleted: { Hyprland.refreshToplevels(); refresh() }

  Timer { id: geometry; interval: 70; onTriggered: Hyprland.refreshToplevels() }
  Connections {
    target: Hyprland
    function onRawEvent(event) {
      const name = event.name
      if (["openwindow","closewindow","movewindow","movewindowv2","activewindowv2","fullscreen",
           "changefloatingmode","moveworkspace","configreloaded","resizewindow","windowresize","workspacev2"].includes(name))
        geometry.restart()
    }
  }
  Process {
    id: reader
    command: ["omaspaces", "overview"]
    stdout: StdioCollector { onStreamFinished: root.entries = Model.roster(text) }
    onRunningChanged: if (!running && root.again) { root.again = false; Qt.callLater(root.refresh) }
  }
  Process {
    id: command
    property string action: ""
    onExited: (code, status) => {
      if (code !== 0 || status !== 0) root.problem = root.t("error")
      else if (!["pin","unpin","close"].includes(action)) root.dismiss()
      root.refresh()
    }
  }
  Timer { running: reader.running; interval: 7000; onTriggered: reader.running = false }

  PanelWindow {
    id: badge
    screen: root.output
    visible: !!root.frame && !root.opened
    color: "transparent"
    exclusionMode: ExclusionMode.Ignore
    WlrLayershell.namespace: "omaspaces-switch"
    WlrLayershell.layer: WlrLayer.Top
    WlrLayershell.keyboardFocus: WlrKeyboardFocus.None
    anchors { left: true; top: true }
    readonly property int waiting: root.entries.filter(e => e.state === "waiting").length
    readonly property var bounds: Model.switchBounds(root.frame)
    implicitWidth: bounds.width
    implicitHeight: bounds.height
    margins.left: bounds.x
    margins.top: bounds.y
    Rectangle {
      anchors { left: parent.left; verticalCenter: parent.verticalCenter }
      width: 32; height: 32; radius: 16
      color: gear.containsMouse ? root.accent : Qt.tint(root.paper, Qt.alpha(root.ink, 0.1))
      border.width: 1
      border.color: Qt.alpha(root.ink, 0.2)
      Accessible.role: Accessible.Button
      Accessible.name: root.t("settings")
      Accessible.onPressAction: root.openSettings()
      ToolTip.text: root.t("settings")
      ToolTip.visible: gear.containsMouse
      ToolTip.delay: 450
      Text {
        anchors.centerIn: parent
        text: "󰒓"
        font.family: root.family
        font.pixelSize: 16
        color: gear.containsMouse ? root.paper : root.ink
      }
      MouseArea { id: gear; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: root.openSettings() }
    }
    Rectangle {
      id: pill
      anchors { right: parent.right; rightMargin: 4; verticalCenter: parent.verticalCenter }
      width: 32; height: 32; radius: 16
      color: hot.containsMouse ? root.accent : Qt.tint(root.paper, Qt.alpha(root.ink, 0.1))
      border.width: 1
      border.color: Qt.alpha(root.ink, 0.2)
      Accessible.role: Accessible.Button
      Accessible.name: root.t("open")
      ToolTip.text: root.t("open") + "   Alt + S"
      ToolTip.visible: hot.containsMouse
      ToolTip.delay: 450
      Accessible.onPressAction: root.toggle()
      Rectangle {
        id: counter
        anchors { right: parent.right; verticalCenter: parent.verticalCenter }
        width: 32; height: 32; radius: 16
        color: "transparent"
        Text {
          anchors.centerIn: parent
          text: root.entries.length
          font.pixelSize: 14; font.bold: true; font.family: root.family
          color: hot.containsMouse ? root.paper : root.ink
        }
        Rectangle {
          anchors { right: parent.right; top: parent.top; rightMargin: -3; topMargin: -2 }
          visible: badge.waiting > 0
          width: 16; height: 16; radius: 8; color: root.urgent
          Text { anchors.centerIn: parent; text: badge.waiting; font.bold: true; font.pixelSize: 11; color: root.paper }
        }
      }
      MouseArea { id: hot; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: root.toggle() }
    }
  }

  PanelWindow {
    id: grid
    screen: root.output
    visible: root.opened && !!root.frame
    anchors { top: true; left: true }
    exclusionMode: ExclusionMode.Ignore
    WlrLayershell.namespace: "omaspaces-grid"
    WlrLayershell.layer: WlrLayer.Overlay
    WlrLayershell.keyboardFocus: WlrKeyboardFocus.Exclusive
    implicitWidth: root.frame ? root.frame.width : 1
    implicitHeight: root.frame ? root.frame.height : 1
    margins.left: root.frame ? root.frame.x : 0
    margins.top: root.frame ? root.frame.y : 0
    color: Qt.alpha(root.paper, 0.83)
    Loader {
      id: loader
      anchors.fill: parent
      active: grid.visible
      sourceComponent: Gallery { controller: root }
    }
  }
}
