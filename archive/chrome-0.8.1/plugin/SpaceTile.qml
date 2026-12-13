pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls
import Quickshell.Wayland

// One Space in the overview: a still of its window, its task, profile and who
// holds it. The parent owns the selection, the actions and every string.
Rectangle {
  id: root

  required property var entry
  // The Space's own toplevel, already matched to it by the parent, or null.
  required property var source
  required property bool selected
  required property string statusText
  required property string fallbackText
  required property color ink
  required property color paper
  required property color accent
  required property color urgent
  required property string family

  // Off under the shell's reduce-motion setting.
  property bool animate: true
  required property var labels
  required property bool confirming
  signal action(string op)

  signal chosen()
  signal hovered()

  readonly property string holder: String(entry && entry.state || "")
  readonly property bool waiting: holder === "waiting"
  readonly property string profile: String(entry && entry.profileName || "")
  readonly property string title: String(entry && entry.name || "") || profile || String(entry && entry.id || "")
  readonly property bool hasPreview: (previewLoader.item as ScreencopyView)?.hasContent ?? false
  readonly property bool hot: hover.hovered

  // 0 at the narrowest tile, 1 at the widest.
  readonly property real grow: Math.max(0, Math.min(1, (width - 220) / 240))
  readonly property int pad: Math.round(8 + 4 * grow)
  readonly property int nameSize: Math.round(13 + 2 * grow)
  readonly property int metaSize: Math.round(11 + grow)
  readonly property color quiet: Qt.alpha(ink, 0.62)

  implicitWidth: 320
  implicitHeight: 232

  color: "transparent"
  HoverHandler { id: hover }

  Accessible.role: Accessible.Button
  Accessible.name: title
  Accessible.description: profile && statusText ? profile + ", " + statusText : profile || statusText
  Accessible.selectable: true
  Accessible.selected: selected
  Accessible.onPressAction: root.chosen()

  Item {
    id: stage
    anchors { top: parent.top; left: parent.left; right: parent.right; bottom: parent.bottom }
    anchors.bottomMargin: 30

    Rectangle {
      anchors.fill: parent
      radius: root.radius
      color: Qt.alpha(root.ink, 0.06)
    }

    Column {
      anchors.centerIn: parent
      width: parent.width - 2 * root.pad
      spacing: 2
      opacity: root.hasPreview ? 0 : 1
      visible: opacity > 0

      Behavior on opacity { enabled: root.animate; NumberAnimation { duration: 140 } }

      Text {
        width: parent.width
        visible: stage.height >= 84 && text !== ""
        horizontalAlignment: Text.AlignHCenter
        textFormat: Text.PlainText
        text: root.title ? String.fromCodePoint(root.title.codePointAt(0)).toUpperCase() : ""
        color: Qt.alpha(root.ink, 0.22)
        font.family: root.family
        font.pixelSize: Math.round(Math.min(stage.height * 0.34, 56))
        font.weight: Font.Light
        Accessible.ignored: true
      }

      Text {
        width: parent.width
        visible: text !== ""
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
        maximumLineCount: 2
        elide: Text.ElideRight
        textFormat: Text.PlainText
        text: root.fallbackText
        color: root.quiet
        font.family: root.family
        font.pixelSize: root.metaSize
        Accessible.ignored: true
      }
    }

    // No view without a toplevel: a ScreencopyView sets up Wayland buffers as
    // soon as it exists, whether or not it has anything to capture.
    Loader {
      id: previewLoader
      anchors.centerIn: parent
      active: root.source !== null && root.source !== undefined
      opacity: root.hasPreview ? 1 : 0

      Behavior on opacity { enabled: root.animate; NumberAnimation { duration: 140 } }

      sourceComponent: ScreencopyView {
        captureSource: root.source
        live: false
        paintCursor: false
        // The view stretches its frame over its own rectangle, so it takes
        // the size that fits the stage at the window's aspect.
        constraintSize: Qt.size(stage.width, stage.height)
        width: Math.round(implicitWidth)
        height: Math.round(implicitHeight)
      }
    }

    Rectangle {
      anchors.fill: parent; anchors.margins: -3
      radius: root.radius + 3; color: "transparent"
      border.width: root.selected ? 3 : root.waiting ? 2 : 1
      border.color: root.selected ? root.accent : root.waiting ? root.urgent : Qt.alpha(root.ink, root.hot ? 0.6 : 0.16)
    }
  }

  RowLayout {
    anchors { bottom: parent.bottom; left: parent.left; right: parent.right; leftMargin: 8; rightMargin: 6 }
    height: 26; spacing: 6
    Rectangle {
      visible: root.waiting || root.holder === "kept" || root.holder === "agent"
      Layout.preferredWidth: Math.min(root.width * 0.42, status.implicitWidth + 12)
      Layout.preferredHeight: 18; radius: 5
      color: root.waiting ? root.urgent : root.holder === "kept" ? root.accent : Qt.alpha(root.ink, 0.11)
      Text {
        id: status
        anchors { fill: parent; leftMargin: 6; rightMargin: 5 }
        verticalAlignment: Text.AlignVCenter
        text: root.statusText; textFormat: Text.PlainText
        color: root.holder === "agent" ? root.ink : root.paper
        font.pixelSize: 11; font.family: root.family; elide: Text.ElideRight
      }
    }
    Text {
      Layout.fillWidth: true; elide: Text.ElideRight; textFormat: Text.PlainText
      text: root.title; color: root.ink; font.family: root.family; font.pixelSize: root.metaSize
    }
    Text {
      Layout.maximumWidth: root.width * 0.25
      elide: Text.ElideRight; textFormat: Text.PlainText
      text: root.profile || root.labels.t("overview.temp")
      color: root.quiet; font.family: root.family; font.pixelSize: root.metaSize
    }
  }

  MouseArea {
    id: pointer
    anchors.fill: parent
    hoverEnabled: true
    cursorShape: Qt.PointingHandCursor

    // An overview that opens under a resting pointer must not take the
    // keyboard's selection, so only a pointer that moves reports a hover.
    property bool reported: false
    onPositionChanged: {
      if (reported) return
      reported = true
      root.hovered()
    }
    onExited: reported = false
    onClicked: root.chosen()
  }
  component Tool: Rectangle {
    id: control
    required property string op
    required property string glyph
    property string title: root.labels.t("overview." + op)
    radius: 16; width: 32; height: 32
    readonly property color ink: actionMouse.containsMouse || op === "unpin" ? root.paper : root.ink
    color: actionMouse.containsMouse || op === "unpin" ? root.accent : root.paper
    border.width: 1; border.color: Qt.alpha(root.ink, 0.22)
    Accessible.role: Accessible.Button
    Accessible.name: title
    Accessible.onPressAction: root.action(op)
    Text {
      anchors.centerIn: parent; text: control.glyph
      font.family: root.family; font.pixelSize: 17
      color: control.ink
    }
    Item {
      visible: control.op === "openWindow"
      anchors.centerIn: parent; width: 18; height: 16
      Rectangle {
        width: 14; height: 12; radius: 2; border.color: control.ink; color: "transparent"
      }
      Rectangle {
        x: 4; y: 4; width: 14; height: 12; radius: 2
        border.color: control.ink; color: control.color
        Text { anchors.centerIn: parent; text: "+"; color: control.ink; font.pixelSize: 11 }
      }
    }
    ToolTip.text: op === "openWindow" ? title + "   W" : title
    ToolTip.visible: actionMouse.containsMouse
    ToolTip.delay: 400
    MouseArea {
      id: actionMouse
      anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
      onClicked: root.action(control.op)
    }
  }
  Tool {
    x: 7; y: 7; op: root.entry.pinned ? "unpin" : "pin"
    glyph: "\u{F0403}"
    visible: root.hot || !!root.entry.pinned
  }
  Row {
    anchors { right: parent.right; rightMargin: 7; top: parent.top; topMargin: 7 }
    spacing: 6; visible: root.hot || root.confirming
    Tool { op: "openWindow"; glyph: "" }
    Tool { op: "close"; glyph: "×" }
  }
  Rectangle {
    anchors.centerIn: stage; visible: root.confirming
    width: confirmText.implicitWidth + 22; height: 36; radius: 8
    color: root.urgent
    Text {
      id: confirmText; anchors.centerIn: parent; font.family: root.family; font.pixelSize: 12
      text: root.labels.t("overview.confirm") + "  ↵"; color: root.paper
    }
    MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: root.action("close") }
  }
}
