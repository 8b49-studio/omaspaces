import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material
import QtQuick.Layouts

ApplicationWindow {
    id: win
    readonly property real textScale: theme.textSize / 12
    readonly property real layoutScale: Math.max(1, textScale)
    width: Math.round(460 * layoutScale)
    height: Math.round(496 * layoutScale)
    minimumWidth: Math.round(410 * layoutScale)
    minimumHeight: Math.round(420 * layoutScale)
    font.pixelSize: Math.round(14 * textScale)
    visible: true
    title: "OmaSpaces"
    color: theme.background

    Material.theme: theme.light ? Material.Light : Material.Dark
    Material.accent: theme.accent
    Material.background: theme.background
    Material.foreground: theme.foreground

    readonly property bool rightToLeft: Qt.application.layoutDirection === Qt.RightToLeft
    // Secondary text is the foreground, dimmed: a theme's own muted color is
    // often too faint to read as text.
    readonly property color quiet: Qt.alpha(theme.foreground, 0.68)
    readonly property color line: theme.colors.selection

    // The chosen space, as its row in the list, or null when there is none.
    readonly property var current: list.currentItem
    // What fills the middle: 0 while the first list is on its way, 1 when
    // there are no spaces, 2 for the list.
    readonly property int view: !backend.loaded ? 0 : list.count === 0 ? 1 : 2
    // Keys act on the list only while no dialog is open.
    property bool settings: Qt.application.arguments.indexOf("--settings") >= 0
    readonly property bool asking: newDialog.visible || closeDialog.visible || importLoader.active
    readonly property bool blocked: asking || help.opened
    readonly property bool canAct: !settings && !blocked && !backend.busy && current !== null
    // A complaint about the list goes when the list reads again; one about
    // an action stays until it is put away.
    readonly property bool dismissible: backend.problem === "ActionFailed" || backend.problem === "ProfileNotListed"

    function statusTitle(status) {
        switch (status) {
        case "waiting": return qsTr("Waiting for you")
        case "human": return qsTr("In your hands")
        case "agent": return qsTr("Agent at work")
        case "kept": return qsTr("Kept")
        }
        return ""
    }

    function problemText() {
        const detail = backend.problemDetail
        switch (backend.problem) {
        case "CommandMissing": return qsTr("The omaspaces command is missing, so there are no spaces to show.")
        case "ListFailed": return detail ? qsTr("Couldn't read the spaces: %1").arg(detail) : qsTr("Couldn't read the spaces.")
        case "ListUnreadable": return qsTr("omaspaces answered with a list this panel can't read.")
        case "ActionFailed": return detail ? qsTr("That didn't work: %1").arg(detail) : qsTr("That didn't work.")
        case "ProfileNotListed": return qsTr("The profile was made, but omaspaces doesn't list it. Open the space again and pick it.")
        }
        return ""
    }

    function primary() {
        if (current.canTake)
            backend.take(current.spaceId, current.spaceRevision)
        else
            backend.show(current.spaceId, current.spaceRevision)
    }

    function askToClose() {
        closeDialog.spaceId = current.spaceId
        closeDialog.spaceRevision = current.spaceRevision
        closeDialog.spaceName = current.name
        closeDialog.open()
    }

    property bool pendingNew: Qt.application.arguments.indexOf("--new") >= 0

    function requestSettings() {
        if (blocked)
            return
        pendingNew = false
        settings = true
        profileSettings.selectDefault()
    }

    function openImport() {
        importLoader.active = true
    }

    Loader {
        id: importLoader
        active: false
        source: "ImportView.qml"
        onLoaded: (item as Dialog).open()
        onStatusChanged: if (status === Loader.Error) active = false
    }
    Connections {
        target: importLoader.item
        function onClosed() {
            if (profileImport.result.id)
                profileSettings.chosenId = profileImport.result.id
            importLoader.active = false
            backend.refresh()
        }
    }

    function requestNewSpace() {
        if (!backend.loaded) {
            pendingNew = true
            return
        }
        pendingNew = false
        if (!blocked && !backend.busy)
            newDialog.createSpace()
    }

    // The list is kept current for as long as the window is open.
    Binding { target: backend; property: "watching"; value: win.visible }
    Connections {
        target: backend
        function onLoadedChanged() {
            if (backend.loaded && (win.pendingNew ||
                    (!win.settings && !backend.profiles.length && !list.count)))
                win.requestNewSpace()
        }
    }

    Shortcut { sequence: "Ctrl+,"; enabled: !win.blocked; onActivated: win.requestSettings() }
    Shortcut { sequence: "?"; enabled: !win.asking && !win.settings; onActivated: help.opened ? help.close() : help.open() }
    Shortcut { sequence: "Up"; enabled: !win.blocked && !win.settings; onActivated: list.decrementCurrentIndex() }
    Shortcut { sequence: "Down"; enabled: !win.blocked && !win.settings; onActivated: list.incrementCurrentIndex() }
    Shortcut { sequence: "Space"; enabled: win.canAct; onActivated: win.primary() }
    Shortcut { sequence: "Return"; enabled: win.canAct; onActivated: win.primary() }
    Shortcut { sequence: "Enter"; enabled: win.canAct; onActivated: win.primary() }
    Shortcut { sequence: "W"; enabled: win.canAct; onActivated: backend.openWindow(win.current.spaceId, win.current.spaceRevision) }
    Shortcut { sequence: "R"; enabled: win.canAct && win.current.canReturn; onActivated: backend.giveBack(win.current.spaceId, win.current.spaceRevision) }
    Shortcut { sequence: "Delete"; enabled: win.canAct; onActivated: win.askToClose() }
    Shortcut { sequence: "N"; enabled: !win.blocked && !win.settings; onActivated: win.requestNewSpace() }
    Shortcut { sequence: "F2"; enabled: win.canAct; onActivated: newDialog.renameSpace(win.current) }
    Shortcut { sequence: "Q"; enabled: !win.blocked; onActivated: win.close() }
    // Escape puts away a complaint first, and closes the panel after.
    Shortcut {
        sequence: "Escape"
        enabled: !win.blocked
        onActivated: {
            if (win.dismissible) backend.dismissProblem()
            else if (win.settings) win.settings = false
            else win.close()
        }
    }

    // A button that shows its key. The ones in the window leave the keyboard
    // to the shortcuts; the ones in a dialog take Tab like its fields.
    component ActionButton: AbstractButton {
        id: control
        property string keys
        property bool primary: false
        property bool stacked: false
        property bool iconOnly: false
        readonly property color ink: primary ? theme.accentForeground : theme.foreground

        focusPolicy: Qt.NoFocus
        implicitHeight: Math.round((stacked ? 44 : 34) * win.layoutScale)
        implicitWidth: content.implicitWidth + (stacked ? 12 : 24)
        opacity: enabled ? 1 : 0.4
        Accessible.name: text

        background: Rectangle {
            radius: theme.radius
            color: control.primary ? theme.accent
                 : control.down ? win.line
                 : control.hovered ? Qt.alpha(win.line, 0.55) : "transparent"
            border.width: control.visualFocus ? 2 : 1
            border.color: control.visualFocus ? theme.foreground : control.primary ? theme.accent : win.line
        }
        contentItem: Item {
            GridLayout {
                id: content
                anchors.centerIn: parent
                columns: control.stacked ? 1 : 2
                columnSpacing: 8
                rowSpacing: 0

                Label {
                    Layout.alignment: Qt.AlignHCenter
                    text: control.text
                    color: control.ink
                    font.pixelSize: Math.round((control.iconOnly ? 18 : 13) * win.textScale)
                }
                Label {
                    Layout.alignment: Qt.AlignHCenter
                    visible: control.keys !== ""
                    text: control.keys
                    color: Qt.alpha(control.ink, 0.62)
                    font.pixelSize: Math.round(11 * win.textScale)
                }
            }
        }
    }

    // Keep the four Space actions in one row even at minimum window width.
    component SpaceButton: ActionButton {
        Layout.fillWidth: true
        stacked: true
        visible: win.current !== null
        enabled: win.canAct
    }

    // Material dims what is behind a dialog with a light veil on a dark
    // theme, which washes the window out; a dark one reads on both.
    component Scrim: Rectangle {
        color: Qt.alpha("black", theme.light ? 0.3 : 0.55)
    }

    // A dialog's title at the size of the window's own.
    component DialogTitle: Label {
        padding: 24
        bottomPadding: 0
        elide: Text.ElideRight
        font.pixelSize: Math.round(18 * win.textScale)
        font.weight: Font.DemiBold
    }

    // Right-to-left languages mirror the window; the Translator sets the
    // application's layout direction.
    Item {
        anchors.fill: parent
        LayoutMirroring.enabled: win.rightToLeft
        LayoutMirroring.childrenInherit: true

        ColumnLayout {
            anchors.fill: parent
            spacing: 0

            RowLayout {
                Layout.fillWidth: true
                Layout.margins: 20
                Layout.bottomMargin: 14
                spacing: 12

                Image {
                    objectName: "appIcon"
                    visible: win.settings || win.width >= 456 * win.layoutScale
                    source: "qrc:/omaspaces-panel.svg"
                    sourceSize.width: 96
                    sourceSize.height: 96
                    Layout.preferredWidth: Math.round(38 * win.layoutScale)
                    Layout.preferredHeight: Layout.preferredWidth
                    Accessible.ignored: true
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    Label {
                        Layout.fillWidth: true
                        text: win.settings ? qsTr("Settings") : "OmaSpaces"
                        font.pixelSize: Math.round(20 * win.textScale)
                        font.weight: Font.DemiBold
                    }
                    // The one thing to know at a glance: is anything waiting.
                    Label {
                        objectName: "summary"
                        Layout.fillWidth: true
                        elide: Text.ElideRight
                        visible: backend.loaded
                        text: win.settings ? "OmaSpaces" : backend.spaces.waiting > 0
                              ? qsTr("%Ln spaces are waiting for you", "", backend.spaces.waiting)
                              : qsTr("Nothing is waiting for you")
                        color: !win.settings && backend.spaces.waiting > 0 ? theme.accent : win.quiet
                        font.pixelSize: Math.round(13 * win.textScale)
                        font.weight: !win.settings && backend.spaces.waiting > 0 ? Font.DemiBold : Font.Normal
                    }
                }

                ActionButton {
                    objectName: "backButton"
                    visible: win.settings
                    text: qsTr("Spaces")
                    keys: "Esc"
                    onClicked: win.settings = false
                }
                ActionButton {
                    objectName: "settingsButton"
                    visible: !win.settings
                    text: "\uF013" // Nerd Fonts gear, matching Omarchy's bar.
                    iconOnly: true
                    implicitWidth: implicitHeight
                    Accessible.name: qsTr("Settings")
                    hoverEnabled: true
                    ToolTip.visible: hovered
                    ToolTip.delay: 450
                    ToolTip.text: qsTr("Settings") + "   Ctrl+,"
                    onClicked: win.requestSettings()
                }
                ActionButton {
                    objectName: "newButton"
                    visible: !win.settings
                    text: qsTr("New space")
                    keys: "N"
                    enabled: backend.loaded && !backend.busy
                    onClicked: win.requestNewSpace()
                }
            }

            // Always there, so the list doesn't jump when a command starts.
            Item {
                Layout.fillWidth: true
                Layout.preferredHeight: 2

                ProgressBar {
                    anchors.fill: parent
                    indeterminate: true
                    visible: backend.busy
                }
                Rectangle {
                    anchors.fill: parent
                    visible: !backend.busy
                    color: win.line
                    opacity: 0.6
                }
            }

            Rectangle {
                id: banner
                objectName: "problem"
                Layout.fillWidth: true
                Layout.margins: 12
                Layout.bottomMargin: 0
                Layout.preferredHeight: bannerRow.implicitHeight + 20
                visible: backend.problem !== "NoProblem"
                radius: theme.radius
                color: Qt.alpha(theme.colors.red, 0.14)
                border.color: theme.colors.red
                Accessible.role: Accessible.AlertMessage
                Accessible.name: bannerText.text

                RowLayout {
                    id: bannerRow
                    anchors.fill: parent
                    anchors.margins: 10
                    anchors.leftMargin: 14
                    spacing: 10

                    Label {
                        id: bannerText
                        objectName: "problemText"
                        Layout.fillWidth: true
                        wrapMode: Text.Wrap
                        textFormat: Text.PlainText
                        text: win.problemText()
                        font.pixelSize: Math.round(13 * win.textScale)
                    }
                    ActionButton {
                        Layout.alignment: Qt.AlignTop
                        visible: win.dismissible
                        text: qsTr("Dismiss")
                        keys: "Esc"
                        onClicked: backend.dismissProblem()
                    }
                }
            }

            StackLayout {
                Layout.fillWidth: true
                Layout.fillHeight: true
                currentIndex: win.settings && backend.loaded ? 3 : win.view

                Item {
                    Label {
                        anchors.centerIn: parent
                        // A complaint says why there is no list; don't promise one beside it.
                        visible: backend.problem === "NoProblem"
                        text: qsTr("Loading…")
                        color: win.quiet
                    }
                }

                Item {
                    Label {
                        objectName: "empty"
                        anchors.centerIn: parent
                        width: Math.min(parent.width - 48, 320)
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.Wrap
                        text: qsTr("No spaces yet. Press N to open one.")
                        color: win.quiet
                    }
                }

                Item {
                    ListView {
                        id: list
                        objectName: "list"
                        anchors.fill: parent
                        anchors.leftMargin: 8
                        anchors.rightMargin: 8
                        clip: true
                        model: backend.spaces
                        boundsBehavior: Flickable.StopAtBounds
                        bottomMargin: 8
                        ScrollBar.vertical: ScrollBar {}
                        Accessible.role: Accessible.List
                        Accessible.name: qsTr("Spaces")

                        delegate: Item {
                            id: row
                            required property int index
                            required property string spaceId
                            required property string spaceRevision
                            required property string name
                            required property string profileName
                            required property string status
                            required property bool onScreen
                            required property bool canTake
                            required property bool canReturn
                            required property bool sectionStart

                            readonly property bool chosen: ListView.isCurrentItem
                            readonly property bool waiting: status === "waiting"
                            readonly property string profileLabel: profileName !== "" ? profileName : qsTr("Temporary")

                            width: ListView.view.width
                            height: card.height + (sectionStart ? heading.height : 0)
                            Accessible.role: Accessible.ListItem
                            Accessible.name: [name, profileLabel, win.statusTitle(status)].join(", ")
                            Accessible.selected: chosen
                            Accessible.onPressAction: { list.currentIndex = index; if (win.canAct) win.primary() }

                            // The first space of each state carries the state's name.
                            Label {
                                id: heading
                                visible: row.sectionStart
                                anchors.left: parent.left
                                anchors.right: parent.right
                                anchors.leftMargin: 12
                                anchors.rightMargin: 12
                                height: Math.round(38 * win.layoutScale)
                                verticalAlignment: Text.AlignBottom
                                bottomPadding: 8
                                elide: Text.ElideRight
                                text: win.statusTitle(row.status)
                                color: row.waiting ? theme.accent : win.quiet
                                font.pixelSize: Math.round(12 * win.textScale)
                                font.weight: Font.DemiBold
                            }

                            Rectangle {
                                id: card
                                anchors.left: parent.left
                                anchors.right: parent.right
                                anchors.bottom: parent.bottom
                                height: Math.round(54 * win.layoutScale)
                                radius: Math.min(4, theme.radius)
                                color: row.chosen ? win.line : hover.hovered ? Qt.alpha(win.line, 0.45) : "transparent"

                                HoverHandler { id: hover }
                                MouseArea {
                                    anchors.fill: parent
                                    onClicked: list.currentIndex = row.index
                                    onDoubleClicked: { list.currentIndex = row.index; if (win.canAct) win.primary() }
                                }

                                // A bar down the side marks a space that needs the user.
                                Rectangle {
                                    visible: row.waiting
                                    anchors.left: parent.left
                                    anchors.top: parent.top
                                    anchors.bottom: parent.bottom
                                    anchors.margins: 8
                                    anchors.leftMargin: 0
                                    width: 3
                                    radius: Math.min(2, theme.radius)
                                    color: theme.accent
                                }

                                RowLayout {
                                    anchors.fill: parent
                                    anchors.leftMargin: 14
                                    anchors.rightMargin: 12
                                    spacing: 12

                                    // Filled while the space is with or waits for the user,
                                    // hollow while it isn't, so color isn't the only cue.
                                    Rectangle {
                                        Layout.preferredWidth: 10
                                        Layout.preferredHeight: 10
                                        radius: 5
                                        color: row.waiting ? theme.accent : row.status === "human" ? theme.foreground : "transparent"
                                        border.width: 2
                                        border.color: row.waiting ? theme.accent
                                                    : row.status === "kept" ? Qt.alpha(theme.foreground, 0.4) : theme.foreground
                                    }

                                    ColumnLayout {
                                        Layout.fillWidth: true
                                        spacing: 1

                                        Label {
                                            Layout.fillWidth: true
                                            elide: Text.ElideRight
                                            textFormat: Text.PlainText
                                            text: row.name
                                            font.pixelSize: Math.round(14 * win.textScale)
                                            font.weight: row.waiting ? Font.DemiBold : Font.Normal
                                        }
                                        Label {
                                            Layout.fillWidth: true
                                            elide: Text.ElideRight
                                            textFormat: Text.PlainText
                                            text: row.onScreen ? qsTr("%1 · on screen").arg(row.profileLabel) : row.profileLabel
                                            color: win.quiet
                                            font.pixelSize: Math.round(12 * win.textScale)
                                        }
                                    }
                                    ActionButton {
                                        objectName: "renameButton"
                                        visible: row.chosen
                                        enabled: win.canAct
                                        text: qsTr("Rename")
                                        keys: "F2"
                                        onClicked: newDialog.renameSpace(row)
                                    }
                                }
                            }
                        }
                    }
                }
                ProfileSettings {
                    id: profileSettings
                    objectName: "profileSettings"
                    panel: win
                    onEditProfile: profile => newDialog.editProfile(profile)
                    onImportRequested: win.openImport()
                }
            }

            Rectangle {
                Layout.fillWidth: true
                visible: !win.settings
                Layout.preferredHeight: 1
                color: win.line
                opacity: 0.6
            }

            RowLayout {
                Layout.fillWidth: true
                Layout.margins: 10
                visible: !win.settings
                spacing: 6

                SpaceButton {
                    objectName: "primaryButton"
                    primary: true
                    text: win.current?.canTake ? qsTr("Take over") : qsTr("Show")
                    keys: "Enter"
                    onClicked: win.primary()
                }
                SpaceButton {
                    objectName: "openWindowButton"
                    text: qsTr("Open alongside")
                    keys: "W"
                    onClicked: backend.openWindow(win.current.spaceId, win.current.spaceRevision)
                }
                SpaceButton {
                    objectName: "returnButton"
                    visible: win.current?.canReturn ?? false
                    text: qsTr("Hand back")
                    hoverEnabled: true
                    ToolTip.visible: hovered
                    ToolTip.delay: 450
                    ToolTip.text: qsTr("Hand back and hide the window")
                    keys: "R"
                    onClicked: backend.giveBack(win.current.spaceId, win.current.spaceRevision)
                }
                SpaceButton {
                    objectName: "closeButton"
                    text: qsTr("Close")
                    keys: "Del"
                    onClicked: win.askToClose()
                }
                Item { Layout.fillWidth: true; visible: win.current === null }
                ActionButton {
                    implicitHeight: Math.round(44 * win.layoutScale)
                    text: "?"
                    Accessible.name: qsTr("Show or hide the shortcuts")
                    onClicked: help.open()
                }
            }
        }
    }

    Dialog {
        id: newDialog
        objectName: "newDialog"
        anchors.centerIn: Overlay.overlay
        modal: true
        focus: true
        padding: 24
        title: editingProfile ? (renaming ? qsTr("Rename profile") : qsTr("New profile"))
             : renaming ? qsTr("Rename space")
             : backend.profiles.length ? qsTr("New space") : qsTr("Create your first profile")
        header: DialogTitle { text: newDialog.title }
        Overlay.modal: Scrim {}
        Material.roundedScale: theme.radius
        // Material's own dialog background leaves the content area see-through
        // with a custom window color.
        background: Rectangle {
            color: theme.background
            border.color: win.line
            radius: theme.radius
        }

        readonly property var choices: {
            const choices = []
            for (const profile of backend.profiles)
                choices.push({ kind: "profile", id: profile.id, name: profile.name })
            choices.push({ kind: "new", id: "", name: qsTr("New profile…") })
            return choices
        }
        readonly property var picked: choices[profileBox.currentIndex] ?? choices[0]
        property string renameId
        property bool editingProfile: false
        property bool importAfterClose: false
        readonly property bool renaming: renameId !== ""
        readonly property bool choosing: !renaming && !editingProfile
        readonly property bool ready: !profileField.visible || profileField.text.trim() !== ""

        function createSpace() {
            editingProfile = false
            renameId = ""
            profileBox.chosen = backend.defaultProfile
            profileBox.restore()
            profileField.text = ""
            open()
        }

        function editProfile(profile) {
            editingProfile = true
            renameId = profile?.id ?? ""
            profileField.text = profile?.name ?? ""
            open()
        }

        function renameSpace(space) {
            editingProfile = false
            renameId = space.spaceId
            profileField.text = space.name
            open()
        }

        function submit() {
            if (ready)
                accept()
        }

        onOpened: {
            if (profileField.visible) {
                profileField.forceActiveFocus()
                profileField.selectAll()
            } else {
                profileBox.forceActiveFocus()
            }
        }
        onClosed: {
            if (importAfterClose) {
                importAfterClose = false
                win.requestSettings()
                win.openImport()
            }
        }
        onAccepted: {
            if (editingProfile && renaming)
                backend.renameProfile(renameId, profileField.text.trim())
            else if (editingProfile)
                backend.createProfile(profileField.text.trim(), false)
            else if (renaming)
                backend.rename(renameId, profileField.text.trim())
            else if (picked.kind === "new")
                backend.createProfile(profileField.text.trim(), true)
            else
                backend.open(picked.id)
        }

        ColumnLayout {
            spacing: 14
            // A popup is not an Item and doesn't inherit the window's
            // mirroring, so its content opts in.
            LayoutMirroring.enabled: win.rightToLeft
            LayoutMirroring.childrenInherit: true

            ColumnLayout {
                Layout.fillWidth: true
                visible: newDialog.choosing && backend.profiles.length > 0
                spacing: 4

                Label {
                    text: qsTr("Profile")
                    color: win.quiet
                    font.pixelSize: Math.round(12 * win.textScale)
                }
                ComboBox {
                    id: profileBox
                    objectName: "profileBox"
                    Layout.fillWidth: true
                    Layout.preferredWidth: Math.round(300 * win.layoutScale)
                    model: newDialog.choices
                    textRole: "name"
                    Material.roundedScale: theme.radius
                    Accessible.name: qsTr("Profile")

                    // Material's elevation shader leaves a transparent popup on the software renderer.
                    popup: Popup {
                        y: profileBox.height + 4
                        width: profileBox.width
                        height: Math.min(profileList.contentHeight + 2 * padding, win.height / 2 - 32)
                        margins: 8
                        padding: 2
                        modal: true
                        dim: false
                        enter: Transition {}
                        exit: Transition {}
                        background: Rectangle {
                            color: theme.background
                            border.color: theme.accent
                            radius: theme.radius
                        }
                        contentItem: ListView {
                            id: profileList
                            clip: true
                            model: profileBox.delegateModel
                            currentIndex: profileBox.highlightedIndex
                            highlightMoveDuration: 0
                            ScrollBar.vertical: ScrollBar {}
                        }
                    }
                    delegate: ItemDelegate {
                        id: choice
                        required property int index
                        required property var model
                        width: ListView.view.width
                        height: Math.round(38 * win.layoutScale)
                        highlighted: profileBox.highlightedIndex === index
                        text: model.name
                        contentItem: Label {
                            text: choice.text
                            textFormat: Text.PlainText
                            verticalAlignment: Text.AlignVCenter
                            elide: Text.ElideRight
                            font.weight: choice.index === profileBox.currentIndex ? Font.DemiBold : Font.Normal
                        }
                        background: Rectangle {
                            color: choice.highlighted ? win.line : theme.background
                        }
                    }
                    Keys.onReturnPressed: event => {
                        event.accepted = !popup.visible
                        if (event.accepted)
                            newDialog.submit()
                    }
                    Keys.onEnterPressed: event => {
                        event.accepted = !popup.visible
                        if (event.accepted)
                            newDialog.submit()
                    }

                    // The list of profiles is refreshed under an open dialog,
                    // and the choice made in it stays the choice.
                    property string chosen: ""
                    function restore() {
                        const index = newDialog.choices.findIndex(c => c.id === chosen)
                        currentIndex = index >= 0 ? index : Math.max(0,
                            newDialog.choices.findIndex(c => c.id === backend.defaultProfile))
                    }
                    onActivated: {
                        chosen = newDialog.picked.id
                        if (newDialog.picked.kind === "new")
                            profileField.forceActiveFocus()
                    }
                    onModelChanged: restore()
                }
            }

            Label {
                objectName: "profileSharing"
                visible: newDialog.choosing
                Layout.fillWidth: true
                Layout.preferredWidth: Math.round(300 * win.layoutScale)
                wrapMode: Text.Wrap
                color: win.quiet
                font.pixelSize: Math.round(12 * win.textScale)
                text: qsTr("Spaces on the same profile share sign-ins and site data.")
            }
            TextField {
                id: profileField
                objectName: newDialog.renaming ? "editedName" : "profileName"
                Layout.fillWidth: true
                Layout.preferredWidth: Math.round(300 * win.layoutScale)
                visible: !newDialog.choosing || newDialog.picked.kind === "new"
                placeholderText: newDialog.renaming && !newDialog.editingProfile ? qsTr("Name") : qsTr("Profile name")
                maximumLength: 80
                Material.roundedScale: theme.radius
                onAccepted: newDialog.submit()
            }
            ActionButton {
                objectName: "firstImportButton"
                Layout.fillWidth: true
                visible: newDialog.choosing && !backend.profiles.length
                focusPolicy: Qt.StrongFocus
                text: qsTr("Import data")
                onClicked: {
                    newDialog.importAfterClose = true
                    newDialog.reject()
                }
            }

            RowLayout {
                Layout.fillWidth: true
                Layout.topMargin: 6
                spacing: 8

                Item { Layout.fillWidth: true }
                ActionButton {
                    focusPolicy: Qt.StrongFocus
                    text: qsTr("Cancel")
                    keys: "Esc"
                    onClicked: newDialog.reject()
                }
                ActionButton {
                    objectName: "openButton"
                    focusPolicy: Qt.StrongFocus
                    primary: true
                    enabled: newDialog.ready
                    text: newDialog.renaming ? qsTr("Save") : newDialog.editingProfile ? qsTr("Create") : qsTr("Open")
                    keys: "Enter"
                    onClicked: newDialog.submit()
                }
            }
        }
    }

    // Escape, or a click outside, answers no: the space stays.
    Dialog {
        id: closeDialog
        objectName: "closeDialog"
        anchors.centerIn: Overlay.overlay
        modal: true
        focus: true
        padding: 24
        title: qsTr("Close this space?")
        header: DialogTitle { text: closeDialog.title }
        Overlay.modal: Scrim {}
        Material.roundedScale: theme.radius
        background: Rectangle {
            color: theme.background
            border.color: win.line
            radius: theme.radius
        }

        // The space the question is about, however the list changes under it.
        property string spaceId
        property string spaceRevision
        property string spaceName

        onAccepted: backend.close(spaceId, spaceRevision)

        // The question has no field to take Enter, so shortcuts do. They live
        // in the dialog: one on the window is blocked while a dialog is open.
        Shortcut { sequence: "Return"; enabled: closeDialog.opened; onActivated: closeDialog.accept() }
        Shortcut { sequence: "Enter"; enabled: closeDialog.opened; onActivated: closeDialog.accept() }

        ColumnLayout {
            spacing: 20
            LayoutMirroring.enabled: win.rightToLeft
            LayoutMirroring.childrenInherit: true

            Label {
                Layout.fillWidth: true
                Layout.preferredWidth: Math.round(300 * win.layoutScale)
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                text: closeDialog.spaceName
                font.weight: Font.DemiBold
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 8

                Item { Layout.fillWidth: true }
                ActionButton {
                    focusPolicy: Qt.StrongFocus
                    text: qsTr("Cancel")
                    keys: "Esc"
                    onClicked: closeDialog.reject()
                }
                ActionButton {
                    focusPolicy: Qt.StrongFocus
                    primary: true
                    text: qsTr("Close")
                    keys: "Enter"
                    onClicked: closeDialog.accept()
                }
            }
        }
    }

    Popup {
        id: help
        objectName: "help"
        anchors.centerIn: Overlay.overlay
        modal: true
        focus: true
        padding: 24
        Overlay.modal: Scrim {}
        background: Rectangle {
            color: theme.background
            border.color: win.line
            radius: theme.radius
        }

        ColumnLayout {
            spacing: 8
            LayoutMirroring.enabled: win.rightToLeft
            LayoutMirroring.childrenInherit: true

            Repeater {
                model: [
                    { keys: "↑ ↓", action: qsTr("Choose a space") },
                    { keys: "Enter / ␣", action: qsTr("Take it over, or show it") },
                    { keys: "W", action: qsTr("Open alongside") },
                    { keys: "R", action: qsTr("Hand back and hide the window") },
                    { keys: "Del", action: qsTr("Close it") },
                    { keys: "N", action: qsTr("Open a new space") },
                    { keys: "F2", action: qsTr("Rename space") },
                    { keys: "Ctrl+,", action: qsTr("Settings") },
                    { keys: "?", action: qsTr("Show or hide the shortcuts") },
                    { keys: "Q, Esc", action: qsTr("Quit") }
                ]
                delegate: RowLayout {
                    required property var modelData
                    spacing: 24

                    Label {
                        Layout.preferredWidth: Math.round(82 * win.layoutScale)
                        text: modelData.keys
                        color: theme.accent
                        font.bold: true
                    }
                    Label { text: modelData.action }
                }
            }
        }
    }
}
