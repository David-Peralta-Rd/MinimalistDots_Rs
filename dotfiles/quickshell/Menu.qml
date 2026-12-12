import QtQuick
import QtQuick.Layouts
import QtQuick.Controls
import Quickshell
import Quickshell.Io
import Quickshell.Wayland
import "."

ShellRoot {
    id: root

    property string entriesPath: Quickshell.env("MD_MENU_ENTRIES") || ""
    property string resultPath: Quickshell.env("MD_MENU_RESULT") || ""
    property int menuWidth: parseInt(Quickshell.env("MD_MENU_WIDTH") || "600")
    property int menuHeight: parseInt(Quickshell.env("MD_MENU_HEIGHT") || "400")
    property string prompt: Quickshell.env("MD_MENU_PROMPT") || ""
    property bool canDelete: (Quickshell.env("MD_MENU_CAN_DELETE") || "false") === "true"
    property bool canWipe: (Quickshell.env("MD_MENU_CAN_WIPE") || "false") === "true"
    property bool submitEmpty: (Quickshell.env("MD_MENU_SUBMIT_EMPTY") || "false") === "true"
    property string wipeLabel: Quickshell.env("MD_MENU_WIPE_LABEL") || "🧹 Borrar todo"
    property string confirmWipeLabel: Quickshell.env("MD_MENU_CONFIRM_WIPE_LABEL") || "¿Seguro? Pulsa otra vez"

    property var entries: []
    property string query: ""
    property var filtered: []
    property int currentIndex: 0
    property bool confirmWipe: false

    Shortcut {
        sequence: "Escape"
        onActivated: root.writeResult('{"type":"cancelled"}')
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
        if (currentIndex >= filtered.length) currentIndex = Math.max(0, filtered.length - 1)
    }

    function writeResult(payload) {
        writeProc.command = ["sh", "-c", "printf '%s' '" + payload + "' > " + resultPath]
        writeProc.running = true
    }

    function selectCurrent() {
        if (filtered.length === 0) {
            if (submitEmpty) writeResult('{"type":"typed","query":"' + query.replace(/"/g, '\\"') + '"}')
            return
        }
        var originalIndex = entries.indexOf(filtered[currentIndex])
        writeResult('{"type":"selected","index":' + originalIndex + '}')
    }

    function deleteCurrent() {
        if (filtered.length === 0) return
        var originalIndex = entries.indexOf(filtered[currentIndex])
        writeResult('{"type":"delete","index":' + originalIndex + '}')
    }

    function requestWipe() {
        if (!confirmWipe) {
            confirmWipe = true
            wipeTimer.restart()
            return
        }
        confirmWipe = false
        wipeTimer.stop()
        writeResult('{"type":"wipe"}')
    }

    PanelWindow {
        implicitWidth: root.menuWidth
        implicitHeight: root.menuHeight
        color: "transparent"

        anchors.top: true
        anchors.left: true
        margins.top: (screen ? Math.round((screen.height - implicitHeight) / 2) : 0)
        margins.left: (screen ? Math.round((screen.width - implicitWidth) / 2) : 0)

        WlrLayershell.namespace: "md.menu"
        WlrLayershell.layer: WlrLayer.Overlay
        WlrLayershell.keyboardFocus: WlrKeyboardFocus.OnDemand

        MouseArea {
            anchors.fill: parent
            onClicked: root.writeResult('{"type":"cancelled"}')
        }

        PanelFrame {
            anchors.fill: parent

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: Theme.framePad
                spacing: Theme.spacingMedium

                Text {
                    visible: root.prompt !== ""
                    Layout.fillWidth: true
                    text: root.prompt
                    color: Theme.textoSuave
                    font.pixelSize: 12
                    font.weight: Font.DemiBold
                    horizontalAlignment: Text.AlignHCenter
                }

                // Barra de búsqueda
                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 44
                    radius: Theme.radiusControl
                    color: Theme.superficie
                    border.width: Theme.borderWidth
                    border.color: search.activeFocus ? Theme.acento : Theme.bordeInactivo
                    Behavior on border.color { ColorAnimation { duration: Theme.animFast } }

                    Row {
                        anchors.fill: parent
                        anchors.margins: 8
                        anchors.leftMargin: 10
                        spacing: 8

                        TextField {
                            id: search
                            width: parent.width - (wipeBtn.visible ? wipeBtn.width + 8 : 0)
                            height: parent.height
                            verticalAlignment: TextInput.AlignVCenter
                            text: root.query
                            color: Theme.texto
                            placeholderTextColor: Theme.textoSuave
                            font.pixelSize: Theme.fontSizeNormal
                            background: null
                            focus: true
                            onTextChanged: { root.query = text; root.updateFilter() }
                            onAccepted: root.selectCurrent()
                            Keys.onEscapePressed: root.writeResult('{"type":"cancelled"}')
                            Keys.onUpPressed: { if (root.currentIndex > 0) root.currentIndex--; }
                            Keys.onDownPressed: { if (root.currentIndex < root.filtered.length - 1) root.currentIndex++ }
                        }

                        ActionButton {
                            id: wipeBtn
                            visible: root.canWipe
                            width: Math.max(106, implicitWidth)
                            height: 28
                            text: root.confirmWipe ? root.confirmWipeLabel : root.wipeLabel
                            accent: Theme.acentoRojo
                            selected: root.confirmWipe
                            onClicked: root.requestWipe()
                        }
                    }
                }

                // Lista
                ListView {
                    id: listView
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    clip: true
                    spacing: 2
                    boundsBehavior: Flickable.StopAtBounds
                    model: root.filtered
                    currentIndex: root.currentIndex
                    onCurrentIndexChanged: root.currentIndex = currentIndex
                    ScrollBar.vertical: SlimScrollBar {}

                    delegate: Rectangle {
                        readonly property bool isCurrent: index === root.currentIndex

                        width: ListView.view.width
                        height: Math.max(40, label.implicitHeight + 16)
                        radius: Theme.radiusControl
                        color: isCurrent ? Theme.alpha(Theme.acento, 0.12) : "transparent"
                        Behavior on color { ColorAnimation { duration: Theme.animFast } }

                        // Marca de acento en la fila seleccionada
                        Rectangle {
                            anchors.left: parent.left
                            anchors.leftMargin: 6
                            anchors.verticalCenter: parent.verticalCenter
                            width: 3
                            height: parent.height - 16
                            radius: 2
                            color: Theme.acento
                            opacity: isCurrent ? 1 : 0
                            Behavior on opacity { NumberAnimation { duration: Theme.animFast } }
                        }

                        Row {
                            anchors.top: parent.top
                            anchors.topMargin: Math.max(8, Math.round((parent.height - label.implicitHeight) / 2))
                            anchors.left: parent.left
                            anchors.leftMargin: 18
                            anchors.right: parent.right
                            anchors.rightMargin: 8
                            spacing: 8

                            Image {
                                width: 24
                                height: 24
                                source: modelData.icon ? ("file://" + modelData.icon) : ""
                                visible: !!modelData.icon
                            }
                            Text {
                                id: label
                                width: parent.width - (modelData.icon ? 32 : 0) - (root.canDelete && index === root.currentIndex ? 34 : 0)
                                text: modelData.label || ""
                                color: isCurrent ? Theme.acento : Theme.texto
                                font.pixelSize: 14
                                font.weight: isCurrent ? Font.DemiBold : Font.Normal
                                wrapMode: Text.WordWrap
                                verticalAlignment: Text.AlignVCenter
                            }
                        }

                        MouseArea {
                            anchors.fill: parent
                            hoverEnabled: true
                            onEntered: root.currentIndex = index
                            onClicked: root.selectCurrent()
                        }

                        // Botón borrar fila
                        Rectangle {
                            visible: root.canDelete && index === root.currentIndex
                            width: 28
                            height: 24
                            radius: 6
                            anchors.right: parent.right
                            anchors.rightMargin: 8
                            anchors.verticalCenter: parent.verticalCenter
                            color: delArea.containsMouse ? Theme.alpha(Theme.acentoRojo, 0.2) : "transparent"
                            Behavior on color { ColorAnimation { duration: Theme.animFast } }

                            Text {
                                anchors.centerIn: parent
                                text: "🗑"
                                color: Theme.texto
                            }

                            MouseArea {
                                id: delArea
                                anchors.fill: parent
                                hoverEnabled: true
                                onClicked: root.deleteCurrent()
                            }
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

    Timer {
        id: wipeTimer
        interval: 3000
        running: false
        repeat: false
        onTriggered: root.confirmWipe = false
    }
}
