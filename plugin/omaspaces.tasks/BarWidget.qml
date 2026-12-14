import QtQuick
import Quickshell
import Quickshell.Io
import qs.Commons
import qs.Commons as Commons
import qs.Ui

BarWidget {
  id: root
  moduleName: "omaspaces.tasks"
  implicitWidth: button.implicitWidth
  implicitHeight: button.implicitHeight
  readonly property string profile: setting("profile", "personal")
  readonly property bool validProfile: /^[a-zA-Z0-9-]{1,32}$/.test(profile)
  property int waiting: 0

  Translations { id: strings; directory: Qt.resolvedUrl("i18n") }

  FileView {
    id: statusFile
    path: root.validProfile ? Quickshell.env("XDG_RUNTIME_DIR") + "/omaspaces-" + root.profile + ".waiting" : ""
    watchChanges: true
    printErrors: false
    onFileChanged: reload()
    onLoaded: root.waiting = Number(text().trim()) || 0
    onLoadFailed: root.waiting = 0
  }

  ShellIpc {
    target: "omaspaces.tasks"
    function count(): int { return root.waiting }
  }

  BarIconButton {
    id: button
    anchors.fill: parent
    bar: root.bar
    text: root.waiting > 0 ? "\u{F17F1}" : "\u{F17F2}"
    labelText: root.waiting > 0 && !root.vertical ? Commons.I18n.formatNumber(root.waiting) : ""
    active: root.waiting > 0
    tooltipText: strings.t(root.waiting > 0 ? "waiting" : "open").arg(root.profile)
    onPressed: function(mouseButton) {
      if (!root.validProfile) return
      if (mouseButton !== Qt.LeftButton) return
      const action = root.waiting > 0 ? "waiting" : "focus"
      Quickshell.execDetached(["env", "OMASPACES_PROFILE=" + root.profile, "omaspaces", action])
    }
  }
}
