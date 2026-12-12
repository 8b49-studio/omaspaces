import QtQuick
import QtQuick.Controls
import qs.Commons as Commons

FocusScope {
  id: grid
  required property var controller
  readonly property var spaces: controller.entries
  readonly property int count: spaces.length + 1
  readonly property int edge: Math.max(12, Math.round(width * 0.023))
  readonly property int gap: Math.max(14, Math.round(width * 0.019))
  readonly property int cols: Math.min(4, Math.max(1, Math.floor((width - edge*2 + gap) / (235 + gap))))
  readonly property int tileWidth: Math.floor((width - edge*2 - gap * (cols - 1)) / cols)
  readonly property int tileHeight: Math.round(Math.max(158, tileWidth * 0.55 + 30))
  readonly property color ink: controller.ink
  readonly property color muted: Qt.alpha(ink, 0.69)
  readonly property string family: controller.family

  function select(index) {
    controller.confirmId = ""
    controller.index = (index + count) % count
    const y = Math.floor(controller.index / cols) * (tileHeight + gap)
    if (y < scroll.contentY) scroll.contentY = y
    else if (y + tileHeight > scroll.contentY + scroll.height) scroll.contentY = y + tileHeight - scroll.height
  }
  function back() {
    const entry = spaces[controller.index]
    if (entry?.state === "human") controller.act(entry, "return")
  }
  focus: true
  Component.onCompleted: { forceActiveFocus(); select(controller.index) }
  Keys.onPressed: event => {
    const k = event.key, i = controller.index
    if (k === Qt.Key_Escape) {
      if (controller.confirmId) controller.confirmId = ""
      else controller.dismiss()
    } else if (k === Qt.Key_Left || k === Qt.Key_Backtab) select(i - 1)
    else if (k === Qt.Key_Tab || k === Qt.Key_Right) select(i + 1)
    else if (k === Qt.Key_S) controller.cycle()
    else if (k === Qt.Key_Up) select(i - cols)
    else if (k === Qt.Key_Down) select(i + cols)
    else if (k === Qt.Key_Return || k === Qt.Key_Enter || k === Qt.Key_Space) {
      if (controller.confirmId && spaces[i] && spaces[i].id === controller.confirmId) controller.act(spaces[i], "close")
      else controller.choose(spaces[i])
    } else if (k === Qt.Key_N) controller.choose(null)
    else if (k === Qt.Key_W && spaces[i]) controller.act(spaces[i], "openWindow")
    else if (k === Qt.Key_R) back()
    else if (k === Qt.Key_Delete) controller.act(spaces[i], "close")
    else return
    event.accepted = true
  }
  MouseArea { anchors.fill: parent; onClicked: controller.dismiss() }
  component LabelButton: Rectangle {
    id: b
    property string label
    signal triggered()
    height: 30; width: txt.implicitWidth + 22
    radius: 15
    color: Qt.alpha(grid.ink, hovering.containsMouse ? 0.22 : 0.08)
    Accessible.role: Accessible.Button
    Accessible.name: label
    Accessible.onPressAction: b.triggered()
    Text { id: txt; anchors.centerIn: parent; font.pixelSize: 12; color: grid.ink; font.family: grid.family; text: b.label }
    MouseArea { id: hovering; anchors.fill: parent; cursorShape: Qt.PointingHandCursor; hoverEnabled: true; onClicked: b.triggered() }
  }
  Text {
    anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; topMargin: 17 }
    text: grid.spaces.length + " " + (grid.spaces.length === 1 ? "Space" : "Spaces")
    font.family: grid.family; font.weight: Font.DemiBold; font.pixelSize: 14; color: grid.ink
  }
  LabelButton {
    anchors { right: parent.right; rightMargin: 12; top: parent.top; topMargin: 10 }
    label: "×   Esc"
    onTriggered: controller.dismiss()
  }
  Flickable {
    id: scroll
    anchors { fill: parent; topMargin: Math.min(82, Math.round(parent.height*0.075) + 32); bottomMargin: 54 }
    clip: true
    boundsBehavior: Flickable.StopAtBounds
    contentHeight: cards.height + 8
    ScrollBar.vertical: ScrollBar {}
    MouseArea { width: scroll.width; height: Math.max(scroll.height, scroll.contentHeight); onClicked: controller.dismiss() }
    Grid {
      id: cards
      x: grid.edge; y: 4; columns: grid.cols; spacing: grid.gap
      Repeater {
        model: grid.spaces.length
        SpaceTile {
          required property int index
          width: grid.tileWidth; height: grid.tileHeight
          radius: 9
          entry: grid.spaces[index] || ({})
          source: entry.pid ? controller.sourceFor(entry) : null
          selected: index === controller.index
          statusText: entry.state ? controller.t(entry.state) : ""
          fallbackText: controller.t("preview")
          ink: grid.ink; paper: controller.paper; accent: controller.accent; urgent: controller.urgent
          family: grid.family
          animate: Commons.Style.duration(120) > 0
          labels: controller.parent.labels
          confirming: controller.confirmId === entry.id
          onChosen: controller.choose(entry)
          onHovered: controller.index = index
          onAction: op => { controller.index = index; controller.act(entry, op) }
        }
      }
      Item {
        readonly property bool full: grid.spaces.length >= 8
        width: grid.tileWidth; height: grid.tileHeight
        Rectangle {
          anchors { fill: parent; bottomMargin: 30 }
          radius: 9
          color: Qt.alpha(grid.ink, add.containsMouse ? 0.12 : 0.035)
          border.width: controller.index === grid.spaces.length ? 2 : 1
          border.color: controller.index === grid.spaces.length ? controller.accent : Qt.alpha(grid.ink, 0.16)
          Text { anchors.centerIn: parent; text: "+"; color: grid.muted; font.pixelSize: 42 }
          Accessible.role: Accessible.Button
          Accessible.name: controller.t(parent.full ? "limit" : "new")
          Accessible.onPressAction: controller.choose(null)
          MouseArea {
            id: add; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
            onPositionChanged: controller.index = grid.spaces.length
            onClicked: controller.choose(null)
          }
        }
        Text {
          anchors.bottom: parent.bottom; anchors.bottomMargin: 5; x: 8
          width: parent.width - 16; elide: Text.ElideRight
          font.family: grid.family; font.pixelSize: 12; color: grid.muted
          text: parent.full ? controller.t("limit") : controller.t("new") + "   N"
        }
      }
    }
  }
  Row {
    anchors { bottom: parent.bottom; bottomMargin: 11; horizontalCenter: parent.horizontalCenter }
    spacing: 10
    Text {
      anchors.verticalCenter: parent.verticalCenter
      visible: grid.width > 570 || !!controller.problem
      color: controller.problem ? controller.urgent : grid.muted
      font.family: grid.family; font.pixelSize: 12
      text: controller.problem || "Alt + S      ←  ↑  ↓  →     " + controller.t("select") + "  ↵"
    }
    LabelButton {
      visible: grid.spaces[controller.index]?.state === "human"
      label: controller.t("back") + "   R"
      onTriggered: grid.back()
    }
  }
}
