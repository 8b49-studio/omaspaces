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
    } else if (entry.state === "agent" || entry.state === "waiting") act(entry, "take")
    else if (frame && entry.id === frame.entry.id) dismiss()
    else act(entry, "show")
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
    const strip = { x: best.x, y: controls.y, width: best.width, height: controls.height }
    best.clearStrip = true
    for (const other of windows) {
      const obj = other.lastIpcObject
      if (!obj || !obj.mapped || obj.hidden || !obj.workspace || obj.workspace.id !== monitor.activeWorkspace.id || other.address === best.address) continue
      if (obj.fullscreen) return null
      if (obj.floating && Model.obscuresSwitch(obj, controls, monitor)) return null
      if (obj.floating && Model.obscuresSwitch(obj, strip, monitor)) best.clearStrip = false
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
      if (code !== 0 || status !== 0) {
        root.problem = root.t("error")
        if (!root.opened) notice.restart()
      } else if (!["pin","unpin","close"].includes(action)) root.dismiss()
      root.refresh()
    }
  }
  Timer { running: reader.running; interval: 7000; onTriggered: reader.running = false }

  Timer { id: notice; interval: 3000 }
  Timer { id: debounce; interval: Qt.styleHints.mouseDoubleClickInterval }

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
    readonly property var entry: root.frame?.entry ?? null
    readonly property string action: Model.controlAction(entry)
    readonly property bool working: entry?.state === "agent"
    readonly property string hint: gear.containsMouse ? root.t("settings")
      : hot.containsMouse ? root.t("open") + "   Alt + S"
      : transfer.containsMouse ? handoff.Accessible.description : ""
    onHintChanged: if (hint) {
      // Hyprland can resize or swap tiles without an IPC event.
      Hyprland.refreshToplevels()
      hintDelay.restart()
    }
    implicitWidth: root.frame?.width ?? 1
    implicitHeight: bounds.height
    margins.left: root.frame?.x ?? 0
    margins.top: bounds.y
    mask: Region { item: controls }

    Rectangle {
      id: wash
      anchors.fill: parent
      visible: badge.working && !!root.frame?.clearStrip
      property real phase: 0.5
      gradient: Gradient {
        orientation: Gradient.Horizontal
        GradientStop { position: 0; color: Qt.alpha(root.accent, 0.05) }
        GradientStop { position: 0.2 + 0.6 * wash.phase; color: Qt.alpha(root.accent, 0.21) }
        GradientStop { position: 1; color: Qt.alpha(root.accent, 0.06) }
      }
      SequentialAnimation on phase {
        running: badge.visible && badge.working && !Commons.Style.reduceMotion
        loops: Animation.Infinite
        NumberAnimation { from: 0; to: 1; duration: Commons.Style.duration(3000); easing.type: Easing.InOutSine }
        NumberAnimation { from: 1; to: 0; duration: Commons.Style.duration(3000); easing.type: Easing.InOutSine }
      }
    }

    Item {
      id: controls
      anchors { right: parent.right; rightMargin: 6; verticalCenter: parent.verticalCenter }
      width: badge.bounds.width
      height: badge.bounds.height
    }
    Rectangle {
      id: handoff
      anchors { left: controls.left; verticalCenter: controls.verticalCenter }
      visible: !!badge.action
      width: Math.max(0, controls.width - 76); height: 32; radius: 16
      readonly property bool give: badge.action === "return-visible"
      readonly property bool compact: width < 100
      readonly property string label: root.t(give ? "give" : "take")
      color: transfer.containsMouse ? root.accent : Qt.tint(root.paper, Qt.alpha(root.accent,
          badge.working ? 0.22 + wash.phase * 0.18 : 0.09))
      border.width: 1
      border.color: Qt.alpha(root.accent, badge.working ? 0.8 : 0.4)
      Accessible.role: Accessible.Button
      Accessible.name: label
      Accessible.description: root.t(give ? "giveHint" : badge.entry?.state === "waiting" ? "waiting" : "agent")
      Accessible.onPressAction: handoff.activate()
      function activate() {
        if (!visible || !badge.action || command.running || debounce.running) return
        debounce.restart()
        root.act(badge.entry, badge.action)
      }
      Row {
        anchors.centerIn: parent
        spacing: 7
        Rectangle {
          anchors.verticalCenter: parent.verticalCenter
          visible: !handoff.compact
          width: 8; height: 8; radius: 4
          border.width: 1
          border.color: transfer.containsMouse ? root.paper : root.accent
          color: handoff.give ? "transparent" : border.color
        }
        Text {
          text: handoff.compact ? root.t(handoff.give ? "back" : "takeShort") : handoff.label
          textFormat: Text.PlainText
          font.family: root.family; font.pixelSize: 12; font.weight: Font.DemiBold
          color: transfer.containsMouse ? root.paper : root.ink
        }
      }
      MouseArea {
        id: transfer
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        property var pressedFrame: null
        onPressed: pressedFrame = root.frame
        onClicked: {
          if (pressedFrame?.address === root.frame?.address && pressedFrame?.entry.id === badge.entry?.id
              && pressedFrame?.entry.revision === badge.entry?.revision) handoff.activate()
        }
      }
    }
    Rectangle {
      anchors { right: controls.right; rightMargin: 40; verticalCenter: parent.verticalCenter }
      width: 32; height: 32; radius: 16
      color: gear.containsMouse ? root.accent : Qt.tint(root.paper, Qt.alpha(root.ink, 0.1))
      border.width: 1
      border.color: Qt.alpha(root.ink, 0.2)
      Accessible.role: Accessible.Button
      Accessible.name: root.t("settings")
      Accessible.onPressAction: root.openSettings()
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
      anchors { right: controls.right; rightMargin: 4; verticalCenter: parent.verticalCenter }
      width: 32; height: 32; radius: 16
      color: hot.containsMouse ? root.accent : Qt.tint(root.paper, Qt.alpha(root.ink, 0.1))
      border.width: 1
      border.color: Qt.alpha(root.ink, 0.2)
      Accessible.role: Accessible.Button
      Accessible.name: root.t("open")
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

  Timer { id: hintDelay; interval: 450 }
  PanelWindow {
    id: hintWindow
    screen: root.output
    visible: badge.visible && (notice.running || (!!badge.hint && !hintDelay.running))
    color: "transparent"
    exclusionMode: ExclusionMode.Ignore
    WlrLayershell.namespace: "omaspaces-hint"
    WlrLayershell.layer: WlrLayer.Top
    WlrLayershell.keyboardFocus: WlrKeyboardFocus.None
    mask: Region {}
    anchors { left: true; top: true }
    implicitWidth: hintText.implicitWidth + 20
    implicitHeight: hintText.implicitHeight + 12
    margins.left: Math.max(0, badge.bounds.x + badge.bounds.width - implicitWidth - 4)
    margins.top: badge.bounds.y + badge.bounds.height + 5
    Rectangle {
      anchors.fill: parent
      radius: 8
      color: root.paper
      border.width: 1
      border.color: notice.running ? root.urgent : Qt.alpha(root.ink, 0.25)
      Text {
        id: hintText
        anchors.centerIn: parent
        text: notice.running ? root.t("error") : badge.hint
        textFormat: Text.PlainText
        font.family: root.family; font.pixelSize: 12
        color: root.ink
      }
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
