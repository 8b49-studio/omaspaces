import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material
import QtQuick.Layouts

Dialog {
    id: view
    objectName: "browserImport"
    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(parent.width - 22, Math.round(460 * scaleFactor))
    height: Math.min(parent.height - 22, contentColumn.implicitHeight + header.height + footer.height + topPadding + bottomPadding + 2 * spacing + 2)
    padding: 16
    topPadding: 8
    bottomPadding: 4
    spacing: 2
    modal: true
    focus: true
    closePolicy: profileImport.importing ? Popup.NoAutoClose : Popup.CloseOnEscape
    Material.theme: theme.light ? Material.Light : Material.Dark
    Material.background: theme.background
    Material.foreground: theme.foreground
    Material.accent: theme.accent
    readonly property real scaleFactor: Math.max(1, theme.textSize / 12)
    readonly property color quiet: Qt.alpha(theme.foreground, 0.74)
    readonly property bool complete: !!profileImport.result.id
    readonly property var source: profileImport.sources[sourceBox.currentIndex] ?? ({})
    readonly property bool hasSource: !!source.id
    readonly property var selected: ({
        bookmarks: bookmarks.enabled && bookmarks.checked,
        history: history.enabled && history.checked,
        extensions: extensions.enabled && extensions.checked,
        emailHint: emailHint.enabled && emailHint.checked
    })
    readonly property bool canStart: !profileImport.busy && !complete && hasSource && nameInput.text.trim() !== ""
        && Object.values(selected).some(value => value)
    readonly property string complaint: {
        switch (profileImport.error) {
        case "": return ""
        case "Authorization declined": return qsTr("Import canceled. No profile was created.")
        case "Authorization unavailable": return qsTr("System confirmation is unavailable. Check the OmaSpaces polkit policy.")
        case "Unknown source profile": return qsTr("The source profile is gone. Scan again.")
        case "Invalid profile name": return qsTr("Choose a shorter profile name with letters or numbers.")
        case "Profile already exists": return qsTr("That name is taken. Choose a different name.")
        case "History unavailable. Close the source browser and retry.": return qsTr("Close the source browser and try again.")
        case "Choose available data":
        case "Nothing to import": return qsTr("No eligible items found in the selected categories.")
        default: return qsTr("Import failed. Check the source profile and try again.")
        }
    }

    onAboutToShow: profileImport.discover()
    background: Rectangle {
        color: theme.background
        radius: theme.radius
        border.color: theme.colors.selection
    }
    Overlay.modal: Rectangle { color: "#99000000" }

    header: Label {
        topPadding: 14
        leftPadding: 16
        rightPadding: 16
        color: theme.foreground
        font.pixelSize: Math.round(18 * view.scaleFactor)
        font.weight: Font.DemiBold
        text: view.complete ? qsTr("Profile created") : qsTr("Import from a browser")
        wrapMode: Text.Wrap
    }

    contentItem: ScrollView {
        id: scroller
        clip: true
        contentWidth: availableWidth
        ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
        ColumnLayout {
            id: contentColumn
            width: scroller.availableWidth
            spacing: 6

            Label {
                Layout.fillWidth: true
                visible: !view.complete && !view.hasSource && !view.complaint
                wrapMode: Text.Wrap
                text: profileImport.busy ? qsTr("Looking for local profiles…") : qsTr("No supported browser profiles found.")
            }
            Label {
                Layout.fillWidth: true
                visible: view.complete
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                text: profileImport.result.name ?? ""
                font.bold: true
            }
            Label {
                Layout.fillWidth: true
                visible: view.complete && (profileImport.result.bookmarks > 0 || profileImport.result.history > 0 || profileImport.result.extensions > 0)
                wrapMode: Text.Wrap
                text: qsTr("Bookmarks %1   ·   Visits %2   ·   Store links %3")
                    .arg(profileImport.result.bookmarks ?? 0)
                    .arg(profileImport.result.history ?? 0)
                    .arg(profileImport.result.extensions ?? 0)
            }
            Label {
                objectName: "emailHintSaved"
                Layout.fillWidth: true
                visible: view.complete && profileImport.result.emailHint === 1
                wrapMode: Text.Wrap
                text: qsTr("Find the email hint for this profile in OmaSpaces settings. OmaSpaces never sends it to websites automatically.")
            }
            ColumnLayout {
                visible: !view.complete && profileImport.sources.length > 0
                enabled: !profileImport.busy
                Layout.fillWidth: true
                spacing: 3
                Label {
                    text: qsTr("Source profile")
                    color: view.quiet
                }
                ComboBox {
                    id: sourceBox
                    objectName: "browserSource"
                    Layout.fillWidth: true
                    model: profileImport.sources
                    textRole: "label"
                    implicitHeight: Math.round(44 * view.scaleFactor)
                    Material.roundedScale: theme.radius
                    Accessible.name: qsTr("Source profile")
                    popup: Popup {
                        y: sourceBox.height
                        width: sourceBox.width
                        height: Math.min(sourcesList.contentHeight + 4, Math.floor(view.height * 0.42))
                        padding: 2
                        modal: true
                        dim: false
                        margins: 8
                        enter: Transition {}
                        exit: Transition {}
                        background: Rectangle { color: theme.background; border.color: theme.accent; radius: theme.radius }
                        contentItem: ListView {
                            id: sourcesList
                            model: sourceBox.delegateModel
                            currentIndex: sourceBox.highlightedIndex
                            clip: true
                            ScrollIndicator.vertical: ScrollIndicator {}
                        }
                    }
                    delegate: ItemDelegate {
                        id: choice
                        required property int index
                        required property var modelData
                        width: ListView.view.width
                        height: Math.round(38 * view.scaleFactor)
                        highlighted: sourceBox.highlightedIndex === index
                        background: Rectangle { color: choice.highlighted ? theme.colors.selection : theme.background }
                        contentItem: Label {
                            text: choice.modelData.label
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                            verticalAlignment: Text.AlignVCenter
                        }
                    }
                    onActivated: view.resetChoices()
                }
                TextField {
                    id: nameInput
                    objectName: "importProfileName"
                    Layout.fillWidth: true
                    Layout.topMargin: 7
                    implicitHeight: Math.round(44 * view.scaleFactor)
                    Material.roundedScale: theme.radius
                    maximumLength: 32
                    placeholderText: qsTr("New profile name")
                    Accessible.name: placeholderText
                    selectByMouse: true
                }
                CheckBox {
                    id: bookmarks
                    objectName: "wantBookmarks"
                    Layout.fillWidth: true
                    implicitHeight: Math.round(30 * view.scaleFactor)
                    enabled: view.source.bookmarks === true
                    text: qsTr("Bookmarks")
                }
                CheckBox {
                    id: history
                    objectName: "wantHistory"
                    Layout.fillWidth: true
                    implicitHeight: Math.round(30 * view.scaleFactor)
                    enabled: view.source.history === true
                    text: qsTr("Browsing history")
                }
                CheckBox {
                    id: extensions
                    objectName: "wantExtensions"
                    Layout.fillWidth: true
                    implicitHeight: Math.round(30 * view.scaleFactor)
                    enabled: view.source.extensions === true
                    text: qsTr("Extension links in bookmarks")
                }
                CheckBox {
                    id: emailHint
                    objectName: "wantEmailHint"
                    Layout.fillWidth: true
                    implicitHeight: Math.round(30 * view.scaleFactor)
                    visible: view.source.emailHint === true
                    enabled: visible
                    text: qsTr("Email hint for sign-in")
                }
            }

            Label {
                Layout.fillWidth: true
                visible: view.hasSource && !profileImport.importing && !view.complaint
                text: qsTr("Passwords and cookies stay in the source browser. Sign in again on each site.")
                color: view.quiet
                font.pixelSize: theme.textSize
                wrapMode: Text.Wrap
            }
        }
    }

    function resetChoices() {
        nameInput.text = source.id ? source.name + " (" + source.browser + ")" : ""
        bookmarks.checked = source.bookmarks === true
        history.checked = false
        extensions.checked = false
        emailHint.checked = false
    }
    onSourceChanged: if (source.id) resetChoices()
    component FormButton: AbstractButton {
        id: action
        property bool primary: false
        implicitHeight: Math.round(34 * view.scaleFactor)
        implicitWidth: contentItem.implicitWidth + 26
        focusPolicy: Qt.StrongFocus
        opacity: enabled ? 1 : 0.45
        background: Rectangle {
            radius: theme.radius
            border.width: action.visualFocus ? 2 : 1
            border.color: action.visualFocus ? theme.foreground : action.primary ? theme.accent : theme.colors.selection
            color: action.primary ? theme.accent : action.hovered ? theme.colors.selection : "transparent"
        }
        contentItem: Label {
            text: action.text
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
            color: action.primary ? theme.accentForeground : theme.foreground
            font.pixelSize: Math.round(13 * view.scaleFactor)
            font.weight: action.primary ? Font.DemiBold : Font.Normal
        }
    }

    footer: ColumnLayout {
        spacing: 6
        Label {
            Layout.fillWidth: true
            Layout.leftMargin: 16
            Layout.rightMargin: 16
            visible: !!view.complaint || profileImport.importing
            color: theme.accent
            wrapMode: Text.Wrap
            text: view.complaint || qsTr("Confirm in the system dialog, then wait for the import to finish.")
        }
        RowLayout {
            Layout.fillWidth: true
            Layout.bottomMargin: 14
            spacing: 8
            Item { Layout.fillWidth: true }
            FormButton {
                text: view.complete ? qsTr("Done") : qsTr("Cancel")
                enabled: !profileImport.importing
                onClicked: view.close()
            }
            FormButton {
                objectName: "importSubmit"
                Layout.rightMargin: 14
                primary: true
                enabled: !profileImport.busy && (view.complete || !view.hasSource || view.canStart || profileImport.error === "Unknown source profile")
                text: view.complete ? qsTr("Open") : (!view.hasSource || profileImport.error === "Unknown source profile") ? qsTr("Scan again") : qsTr("Import…")
                onClicked: {
                    if (view.complete) {
                        const id = profileImport.result.id
                        view.close()
                        backend.open(id)
                    } else if (!view.hasSource || profileImport.error === "Unknown source profile") {
                        profileImport.discover()
                    } else if (view.canStart) {
                        profileImport.start(sourceBox.currentIndex, nameInput.text.trim(), view.selected)
                    }
                }
            }
        }
    }
}
