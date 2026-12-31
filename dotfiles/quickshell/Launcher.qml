import QtQuick
import QtQuick.Layouts
import QtQuick.Controls
import Quickshell
import Quickshell.Io
import Quickshell.Wayland
import "."

ShellRoot {
    id: root

    property string entriesPath: Quickshell.env("MD_LAUNCHER_ENTRIES") || ""
    property string resultPath: Quickshell.env("MD_LAUNCHER_RESULT") || ""
    property string prompt: Quickshell.env("MD_LAUNCHER_PROMPT") || "🚀"
    property var entries: []
    property string query: ""
    property var filtered: []

    Shortcut {
        sequence: "Escape"
        onActivated: root.cancel()
    }

    FileView {
        id: entriesFile
        path: root.entriesPath
        preload: true
        watchChanges: true
        onLoaded: {
            try { root.entries = JSON.parse(entriesFile.text()) } catch (e) { root.entries = [] }
            root.updateFilter()
        }
    }

    Component.onCompleted: search.forceActiveFocus()

    function updateFilter() {
        var q = query.toLowerCase()
        filtered = entries.filter(function(e) {
            return (e.label || "").toLowerCase().indexOf(q) !== -1
        })
    }

    function select(index) {
        writeResult('{"selected":' + index + '}')
    }

    function cancel() {
        writeResult('{"selected":-1}')
    }

    function writeResult(payload) {
        writeProc.command = ["sh", "-c", "printf '%s' '" + payload + "' > " + resultPath]
        writeProc.running = true
    }

    PanelWindow {
        implicitWidth: 500
        implicitHeight: 460
        color: "transparent"

        anchors.top: true
        anchors.left: true
        margins.top: (screen ? Math.round((screen.height - implicitHeight) / 2) : 0)
        margins.left: (screen ? Math.round((screen.width - implicitWidth) / 2) : 0)

        WlrLayershell.namespace: "md.launcher"
        WlrLayershell.layer: WlrLayer.Overlay
        WlrLayershell.keyboardFocus: WlrKeyboardFocus.OnDemand

        MouseArea {
            anchors.fill: parent
            onClicked: root.cancel()
        }

        PanelFrame {
            anchors.fill: parent

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: Theme.framePad
                spacing: Theme.spacingMedium

                // Buscador
                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 42
                    radius: Theme.radiusControl
                    color: Theme.superficie
                    border.width: Theme.borderWidth
                    border.color: search.activeFocus ? Theme.acento : Theme.bordeInactivo
                    Behavior on border.color { ColorAnimation { duration: Theme.animFast } }

                    TextField {
                        id: search
                        anchors.fill: parent
                        anchors.leftMargin: 12
                        anchors.rightMargin: 12
                        verticalAlignment: TextInput.AlignVCenter
                        placeholderText: root.prompt
                        color: Theme.texto
                        placeholderTextColor: Theme.textoSuave
                        font.pixelSize: Theme.fontSizeNormal
                        background: null
                        focus: true
                        onTextChanged: { root.query = text; root.updateFilter() }
                        onAccepted: {
                            if (root.filtered.length > 0) root.select(root.filtered[0].index)
                        }
                        Keys.onEscapePressed: root.cancel()
                    }
                }

                // Lista
                ListView {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    clip: true
                    spacing: 2
                    boundsBehavior: Flickable.StopAtBounds
                    model: root.filtered
                    ScrollBar.vertical: SlimScrollBar {}

                    delegate: Rectangle {
                        width: ListView.view.width
                        height: 40
                        radius: Theme.radiusControl
                        color: mouseArea.containsMouse ? Theme.hover : "transparent"
                        border.width: mouseArea.containsMouse ? Theme.borderWidth : 0
                        border.color: Theme.alpha(Theme.acento, 0.55)
                        Behavior on color { ColorAnimation { duration: Theme.animFast } }

                        // Marca de acento al pasar el cursor
                        Rectangle {
                            anchors.left: parent.left
                            anchors.leftMargin: 6
                            anchors.verticalCenter: parent.verticalCenter
                            width: 3
                            height: parent.height - 16
                            radius: 2
                            color: Theme.acento
                            opacity: mouseArea.containsMouse ? 1 : 0
                            Behavior on opacity { NumberAnimation { duration: Theme.animFast } }
                        }

                        Row {
                            anchors.verticalCenter: parent.verticalCenter
                            anchors.left: parent.left
                            anchors.leftMargin: 18
                            spacing: 10

                            Image {
                                width: 26
                                height: 26
                                sourceSize: Qt.size(52, 52)
                                source: modelData.icon
                                    ? ("file://" + encodeURI(modelData.icon).replace(/#/g, "%23").replace(/\?/g, "%3F"))
                                    : ""
                                visible: !!modelData.icon
                                fillMode: Image.PreserveAspectFit
                                smooth: true
                                asynchronous: true
                            }
                            Text {
                                text: modelData.label || ""
                                color: Theme.texto
                                font.pixelSize: Theme.fontSizeNormal
                                verticalAlignment: Text.AlignVCenter
                            }
                        }

                        MouseArea {
                            id: mouseArea
                            anchors.fill: parent
                            hoverEnabled: true
                            onClicked: root.select(modelData.index)
                        }
                    }
                }
            }
        }
    }

    Process {
        id: writeProc
        onExited: Qt.quit()
    }

    Keys.onEscapePressed: root.cancel()
}