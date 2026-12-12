import QtQuick
import Quickshell
import Quickshell.Io
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import "Model.js" as Model

BarWidget {
  id: root
  moduleName: "omaspaces.browser"
  implicitWidth: button.implicitWidth
  implicitHeight: button.implicitHeight
  visible: !(idle && setting("hideWhenIdle", false))

  readonly property string shortcut: "Super + Alt + B"
  readonly property string stateHome: Quickshell.env("XDG_STATE_HOME") || (Quickshell.env("HOME") + "/.local/state")
  // omaspaces touches this file on every change of a Space's state.
  readonly property string markerPath: (Quickshell.env("OMASPACES_HOME") || (stateHome + "/omaspaces")) + "/desktop.changed"

  // Spaces counted by who holds them; null until read, and when unreadable.
  property var counts: null
  readonly property int waiting: counts ? counts.waiting : 0
  readonly property bool idle: counts !== null && Model.total(counts) === 0

  // A change that lands while a summary is being read is read once that run ends.
  property bool refreshPending: false
  property bool markerMissing: false
  property bool markerRewatched: false

  readonly property string tooltip: {
    var lines = [strings.t("tooltip.title").arg(root.shortcut)]
    if (!root.counts) lines.push(strings.t("tooltip.unavailable"))
    else if (root.idle) lines.push(strings.t("tooltip.idle"))
    else {
      for (var i = 0; i < Model.KINDS.length; i++) {
        var count = root.counts[Model.KINDS[i]]
        if (count > 0) lines.push(strings.tn("tooltip." + Model.KINDS[i], count).arg(Commons.I18n.formatNumber(count)))
      }
    }
    return lines.join("\n")
  }

  function refresh() {
    if (reader.running) refreshPending = true
    else reader.running = true
  }

  function accept(raw) {
    counts = Model.parseSummary(raw)
    if (overview.item) overview.item.refresh()
    // A FileView cannot watch a file whose folder is missing, and the first
    // summary is what creates both. Watch again once they exist, and read
    // again for a change that landed before the watch did.
    if (counts && markerMissing && !markerRewatched) {
      markerRewatched = true
      marker.reload()
      refresh()
    }
  }

  function activate(mouseButton) {
    if (mouseButton !== Qt.LeftButton || !root.bar) return
    if (overview.item?.frame) overview.item.toggle()
    else root.bar.run("omaspaces panel")
  }

  function cycleFocused() {
    if (overview.item?.focused) overview.item.cycle()
  }

  ShellIpc {
    target: "omaspaces.browser"
    function cycle(): void { root.broadcast("cycleFocused") }
    function version(): string { return "0.5.0" }
  }

  Loader {
    id: overview
    active: !!root.bar && !root.bar.sessionLocked && root.setting("chromeOverview", true)
            && !!root.counts && (root.counts.human + root.counts.kept > 0)
            && Quickshell.env("QT_QPA_PLATFORM") !== "offscreen"
    source: Qt.resolvedUrl("Overview.qml")
    property var output: root.QsWindow.window ? root.QsWindow.window.screen : null
    property var labels: strings
    property string typeface: root.bar ? root.bar.fontFamily : ""
    property bool previews: root.setting("previews", true)
  }

  Component.onCompleted: refresh()

  Translations { id: strings; directory: Qt.resolvedUrl("i18n") }

  FileView {
    id: marker
    path: root.markerPath
    watchChanges: true
    printErrors: false
    onFileChanged: root.refresh()
    onLoadFailed: root.markerMissing = true
  }

  Process {
    id: reader
    command: ["omaspaces", "summary"]
    stdout: StdioCollector { onStreamFinished: root.accept(text) }
    onRunningChanged: {
      if (running || !root.refreshPending) return
      root.refreshPending = false
      Qt.callLater(root.refresh)
    }
  }

  // A summary that hangs would hold back every later one.
  Timer {
    interval: 10000
    running: reader.running
    onTriggered: reader.running = false
  }

  BarIconButton {
    id: button
    anchors.fill: parent
    bar: root.bar
    text: root.waiting > 0 ? "\u{F17F1}" : "\u{F17F2}"
    labelText: root.waiting > 0 && !root.vertical ? Commons.I18n.formatNumber(root.waiting) : ""
    active: root.waiting > 0
    dimmed: !root.counts || root.idle
    tooltipText: root.tooltip
    onPressed: function(mouseButton) { root.activate(mouseButton) }
  }
}
