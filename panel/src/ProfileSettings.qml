import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material
import QtQuick.Layouts

Item {
    id: page
    required property var panel
    signal editProfile(var profile)
    signal importRequested()

    // Selection belongs to the profile ID. Renaming a profile can move its row.
    property string chosenId
    readonly property var profiles: backend.profiles
    readonly property var selected: profiles.find(p => p.id === chosenId)
                                   ?? profiles.find(p => p.id === backend.defaultProfile) ?? null
    readonly property bool ready: visible && !panel.blocked && !backend.busy
    readonly property bool canOpen: ready && selected !== null
    readonly property int index: selected ? profiles.findIndex(p => p.id === selected.id) : -1
    readonly property bool compact: height < (profiles.length > 2 ? 455 : 385) * panel.layoutScale
    // Keep the address out of the model, and reveal it only on request.
    property string revealedEmail
    property bool copied: false
    property bool hintUnavailable: false
    function hideHint() {
        revealedEmail = ""
        hintUnavailable = false
        copied = false
    }
    onSelectedChanged: hideHint()
    onVisibleChanged: hideHint()
    Connections {
        target: page.panel
        function onActiveChanged() { if (!page.panel.active) page.hideHint() }
    }

    function selectDefault() {
        chosenId = backend.defaultProfile
    }

    function choose(step) {
        const next = index + step
        forceActiveFocus()
        if (next >= 0 && next < profiles.length)
            chosenId = profiles[next].id
    }

    function submit() {
        const button = panel.activeFocusItem
        if (button instanceof AbstractButton && button.visible && button.enabled)
            button.click()
        else if (canOpen)
            backend.open(selected.id)
    }

    Connections {
        target: backend
        function onProfileCreated(id) { page.chosenId = id }
    }

    Shortcut { sequence: "Up"; enabled: page.canOpen; onActivated: page.choose(-1) }
    Shortcut { sequence: "Down"; enabled: page.canOpen; onActivated: page.choose(1) }
    Shortcut { sequence: "N"; enabled: page.ready; onActivated: page.editProfile(null) }
    Shortcut { sequence: "F2"; enabled: page.canOpen; onActivated: page.editProfile(page.selected) }
    Shortcut { sequence: "Return"; enabled: page.ready; onActivated: page.submit() }
    Shortcut { sequence: "Enter"; enabled: page.ready; onActivated: page.submit() }

    component Action: AbstractButton {
        id: action
        property bool primary: false
        property bool link: false
        property string key
        readonly property color ink: primary ? theme.accentForeground : theme.foreground
        implicitHeight: Math.round((link ? 40 : 34) * page.panel.layoutScale)
        implicitWidth: caption.implicitWidth + 20
        opacity: enabled ? 1 : 0.45
        Accessible.name: text
        focusPolicy: Qt.TabFocus
        background: Rectangle {
            radius: theme.radius
            border.width: action.visualFocus ? 2 : 1
            border.color: action.visualFocus ? theme.foreground : action.primary ? theme.accent : page.panel.line
            color: action.primary ? theme.accent
                 : action.down ? page.panel.line : Qt.alpha(page.panel.line, action.hovered ? 0.6 : action.link ? 0.16 : 0)
        }

        contentItem: Item {
            RowLayout {
                id: caption
                anchors.fill: parent
                anchors.leftMargin: 8
                anchors.rightMargin: 8
                spacing: 6
                Label {
                    Layout.fillWidth: true
                    text: action.text
                    color: action.ink
                    textFormat: Text.PlainText
                    horizontalAlignment: action.link ? Text.AlignLeft : Text.AlignHCenter
                    elide: Text.ElideRight
                    font.pixelSize: Math.round(13 * page.panel.textScale)
                    font.weight: action.primary ? Font.DemiBold : Font.Normal
                }
                Label {
                    visible: action.key !== ""
                    text: action.key
                    color: Qt.alpha(action.ink, 0.72)
                    font.pixelSize: Math.round((action.link ? 16 : 11) * page.panel.textScale)
                }
            }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: Math.round((page.compact ? 12 : 16) * page.panel.layoutScale)
        spacing: Math.round((page.compact ? 6 : 10) * page.panel.layoutScale)

        RowLayout {
            Layout.fillWidth: true
            Label {
                Layout.fillWidth: true
                text: qsTr("Profiles")
                font.pixelSize: Math.round(16 * page.panel.textScale)
                font.weight: Font.DemiBold
            }
            Action {
                objectName: "createProfileButton"
                text: qsTr("New profile")
                key: "N"
                enabled: page.ready
                onClicked: page.editProfile(null)
            }
        }

        ListView {
            id: profilesList
            objectName: "profilesList"
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: 3
            model: page.profiles
            // Replacing a JS model can reset the internal cursor to row zero.
            function alignSelection() {
                currentIndex = page.index
                if (currentIndex >= 0)
                    positionViewAtIndex(currentIndex, ListView.Contain)
            }
            onModelChanged: Qt.callLater(alignSelection)
            onVisibleChanged: if (visible) Qt.callLater(alignSelection)
            onHeightChanged: if (visible) Qt.callLater(alignSelection)
            Connections {
                target: page
                function onIndexChanged() { Qt.callLater(profilesList.alignSelection) }
            }
            ScrollBar.vertical: ScrollBar {
                id: scroll
                implicitWidth: 6
                policy: profilesList.contentHeight > profilesList.height ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
            }
            boundsBehavior: Flickable.StopAtBounds
            Accessible.role: Accessible.List
            Accessible.name: qsTr("Profiles")
            Label {
                anchors.centerIn: parent
                width: parent.width - 12
                visible: !profilesList.count
                wrapMode: Text.Wrap
                horizontalAlignment: Text.AlignHCenter
                text: qsTr("Create your first profile or import one from another browser.")
                color: page.panel.quiet
                font.pixelSize: Math.round(13 * page.panel.textScale)
            }
            delegate: AbstractButton {
                id: row
                required property var modelData
                readonly property bool chosen: modelData.id === page.selected?.id
                readonly property bool preferred: modelData.id === backend.defaultProfile
                width: ListView.view.width - (scroll.visible ? scroll.width + 3 : 0)
                height: Math.round((page.compact ? 40 : 48) * page.panel.layoutScale)
                focusPolicy: Qt.NoFocus
                Accessible.name: modelData.name + (preferred ? ", " + qsTr("Default") : "")
                Accessible.role: Accessible.ListItem
                Accessible.selected: chosen
                enabled: page.ready
                onClicked: {
                    page.forceActiveFocus()
                    page.chosenId = modelData.id
                }
                background: Rectangle {
                    radius: theme.radius
                    color: row.chosen ? page.panel.line : row.hovered ? Qt.alpha(page.panel.line, 0.45) : "transparent"
                }
                contentItem: RowLayout {
                    spacing: 10
                    Item { implicitWidth: 0 }
                    Rectangle {
                        Layout.preferredHeight: Math.round(28 * page.panel.layoutScale)
                        Layout.preferredWidth: Layout.preferredHeight
                        radius: height / 2
                        color: row.chosen ? theme.accent : Qt.alpha(theme.foreground, 0.12)
                        Label {
                            anchors.centerIn: parent
                            text: row.modelData.name.slice(0, 1).toUpperCase()
                            font.weight: Font.DemiBold
                            color: row.chosen ? theme.accentForeground : theme.foreground
                        }
                    }
                    Label {
                        Layout.fillWidth: true
                        text: row.modelData.name
                        textFormat: Text.PlainText
                        font.weight: row.chosen ? Font.DemiBold : Font.Normal
                        elide: Text.ElideRight
                    }
                    Label {
                        visible: row.preferred
                        text: qsTr("Default")
                        font.pixelSize: Math.round(12 * page.panel.textScale)
                        color: row.chosen ? theme.foreground : theme.accent
                    }
                    Item { implicitWidth: 4 }
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            visible: page.selected !== null
            spacing: 6
            Action {
                objectName: "renameProfileButton"
                text: qsTr("Rename")
                key: page.width >= 450 * page.panel.layoutScale ? "F2" : ""
                enabled: page.canOpen
                onClicked: page.editProfile(page.selected)
            }
            Action {
                objectName: "defaultProfileButton"
                text: qsTr("Set as default")
                enabled: page.canOpen && page.selected.id !== backend.defaultProfile
                onClicked: backend.setDefaultProfile(page.selected.id)
            }
            Action {
                objectName: "profileOpenButton"
                Layout.fillWidth: true
                primary: true
                text: qsTr("New space")
                enabled: page.canOpen
                onClicked: backend.open(page.selected.id)
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: 6
            visible: page.visible && page.selected !== null && backend.hasLoginHint(page.selected.id)
            Action {
                objectName: "showEmailHint"
                Layout.fillWidth: true
                visible: !page.revealedEmail
                text: page.hintUnavailable ? qsTr("Email unavailable") : qsTr("Show sign-in email")
                key: "@"
                link: true
                enabled: page.canOpen
                onClicked: {
                    page.revealedEmail = backend.loginHint(page.selected.id)
                    page.hintUnavailable = !page.revealedEmail
                }
            }
            TextInput {
                id: email
                objectName: "emailHintText"
                Layout.fillWidth: true
                visible: !!page.revealedEmail
                text: page.revealedEmail
                readOnly: true
                selectByMouse: true
                color: theme.foreground
                font.pixelSize: Math.round(13 * page.panel.textScale)
                clip: true
                Accessible.name: qsTr("Sign-in email")
            }
            Action {
                objectName: "copyEmailHint"
                visible: email.visible
                enabled: page.canOpen
                text: page.copied ? qsTr("Copied") : qsTr("Copy")
                onClicked: {
                    email.selectAll()
                    email.copy()
                    email.deselect()
                    page.copied = true
                }
            }
            Action {
                objectName: "hideEmailHint"
                visible: email.visible
                text: qsTr("Hide")
                onClicked: page.hideHint()
            }
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.topMargin: 4
            Layout.bottomMargin: 4
            implicitHeight: 1
            color: page.panel.line
        }
        Action {
            objectName: "importButton"
            Layout.fillWidth: true
            text: qsTr("Import from another browser")
            key: "→"
            link: true
            enabled: page.ready
            onClicked: page.importRequested()
        }
        Action {
            objectName: "chromeSettingsButton"
            Layout.fillWidth: true
            text: page.selected ? qsTr("Chrome settings · %1").arg(page.selected.name) : qsTr("Chrome settings")
            key: "↗"
            link: true
            enabled: page.canOpen
            onClicked: backend.chromeSettings(page.selected.id)
        }
    }
}
