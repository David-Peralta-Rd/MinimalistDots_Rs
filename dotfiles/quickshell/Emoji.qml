import QtQuick
import QtQuick.Layouts
import QtQuick.Controls
import Quickshell
import Quickshell.Io
import Quickshell.Wayland
import "."

ShellRoot {
    id: root

    property string dataPath: Quickshell.env("MD_EMOJI_DATA") || ""
    property var emojis: []
    property var categories: []
    property string selectedCategory: "all"
    property string query: ""
    property string lastEmoji: ""

    FileView {
        id: dataFile
        path: root.dataPath
        preload: true
        watchChanges: false
        onLoaded: {
            try {
                const d = JSON.parse(dataFile.text())
                root.emojis = d.emojis || []
                root.categories = d.categories || []
            } catch (e) {
                root.emojis = []
                root.categories = []
            }
        }
    }

    function filteredEmojis() {
        const q = root.query.trim().toLowerCase()
        return root.emojis.filter(function(e) {
            if (root.selectedCategory !== "all" && e.category !== root.selectedCategory) return false
            if (q === "") return true
            return (e.emoji + " " + (e.name || "")).toLowerCase().indexOf(q) !== -1
        })
    }

    Shortcut {
        sequence: "Escape"
        onActivated: Qt.quit()
    }

    Component.onCompleted: searchField.forceActiveFocus()

    PanelWindow {
        implicitWidth: 460
        implicitHeight: 560
        color: "transparent"

        anchors.top: true
        anchors.left: true
        margins.top: (screen ? Math.round((screen.height - implicitHeight) / 2) : 0)
        margins.left: (screen ? Math.round((screen.width - implicitWidth) / 2) : 0)

        WlrLayershell.namespace: "md.emoji"
        WlrLayershell.layer: WlrLayer.Overlay
        WlrLayershell.keyboardFocus: WlrKeyboardFocus.OnDemand

        // Clic fuera cierra
        MouseArea {
            anchors.fill: parent
            onClicked: Qt.quit()
        }

        PanelFrame {
            id: card
            z: 1
            anchors.centerIn: parent
            width: 420
            height: 520

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: Theme.framePad + 2
                spacing: 10

                Text {
                    text: "😀  Emojis"
                    color: Theme.texto
                    font.pixelSize: 16
                    font.weight: Font.Bold
                }

                // Búsqueda
                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 40
                    radius: Theme.radiusControl
                    color: Theme.superficie
                    border.width: 1
                    border.color: searchField.activeFocus ? Theme.acento : Theme.bordeInactivo
                    Behavior on border.color { ColorAnimation { duration: Theme.animFast } }

                    TextField {
                        id: searchField
                        anchors.fill: parent
                        anchors.leftMargin: 12
                        anchors.rightMargin: 12
                        verticalAlignment: TextInput.AlignVCenter
                        placeholderText: Quickshell.env("MD_EMOJI_SEARCH") || "Buscar…"
                        color: Theme.texto
                        placeholderTextColor: Theme.textoSuave
                        font.pixelSize: 13
                        background: null
                        onTextChanged: root.query = text
                        Keys.onEscapePressed: Qt.quit()
                    }
                }

                // Categorías
                Flow {
                    Layout.fillWidth: true
                    spacing: 6
                    Repeater {
                        model: root.categories
                        ActionButton {
                            height: 28
                            radius: 14
                            fontSize: 11
                            text: modelData.label || modelData.key
                            selected: root.selectedCategory === modelData.key
                            onClicked: root.selectedCategory = modelData.key
                        }
                    }
                }

                // Grid de emojis
                GridView {
                    id: grid
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    cellWidth: 64
                    cellHeight: 64
                    clip: true
                    boundsBehavior: Flickable.StopAtBounds
                    model: root.filteredEmojis()
                    ScrollBar.vertical: SlimScrollBar {}

                    delegate: Rectangle {
                        width: 60
                        height: 60
                        radius: Theme.radiusControl
                        color: emojiMa.containsMouse ? Theme.hover : "transparent"
                        border.width: emojiMa.containsMouse ? 1 : 0
                        border.color: Theme.alpha(Theme.acento, 0.55)
                        Behavior on color { ColorAnimation { duration: Theme.animFast } }

                        Column {
                            anchors.centerIn: parent
                            spacing: 2

                            Text {
                                anchors.horizontalCenter: parent.horizontalCenter
                                text: modelData.emoji
                                font.pixelSize: 26
                            }
                            Text {
                                width: 56
                                anchors.horizontalCenter: parent.horizontalCenter
                                text: modelData.name || ""
                                color: Theme.textoSuave
                                font.pixelSize: 8
                                elide: Text.ElideRight
                                horizontalAlignment: Text.AlignHCenter
                            }
                        }

                        MouseArea {
                            id: emojiMa
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: root.copyEmoji(modelData.emoji)
                        }
                    }
                }
            }
        }
    }

    Process {
        id: copyProc
        onExited: {
            notifyProc.command = ["notify-send", (Quickshell.env("MD_EMOJI_COPIED") || "Se copió emoji: {emoji}").replace("{emoji}", root.lastEmoji)]
            notifyProc.running = true
        }
    }

    Process {
        id: notifyProc
        onExited: Qt.quit()
    }

    function copyEmoji(e) {
        root.lastEmoji = e
        copyProc.command = ["wl-copy", e]
        copyProc.running = true
    }
}
