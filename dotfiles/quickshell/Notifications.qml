import QtQuick
import QtQuick.Controls
import Quickshell
import Quickshell.Io
import Quickshell.Wayland
import "."

ShellRoot {
    id: root

    property string statePath: Quickshell.env("MD_NOTIFICATIONS_STATE") || "/tmp/md-notifications.json"
    property var notifications: []

    Shortcut {
        sequence: "Escape"
        onActivated: closeAllProc.running = true
    }

    FileView {
        id: stateFile
        path: root.statePath
        preload: true
        watchChanges: true
        onLoaded: {
            try { root.notifications = JSON.parse(stateFile.text()) } catch (e) { root.notifications = [] }
        }
        onFileChanged: {
            try { stateFile.reload() } catch (e) {}
            try { root.notifications = JSON.parse(stateFile.text()) } catch (e) { root.notifications = [] }
        }
    }

    PanelWindow {
        implicitWidth: 340
        implicitHeight: notifColumn.implicitHeight
        visible: root.notifications.length > 0
        color: "transparent"

        anchors.top: true
        anchors.right: true
        margins.top: 10
        margins.right: 10

        WlrLayershell.namespace: "md.notifications"
        WlrLayershell.layer: WlrLayer.Overlay
        WlrLayershell.keyboardFocus: WlrKeyboardFocus.None
        WlrLayershell.exclusiveZone: 0

        mask: Region { item: notifColumn }

        Column {
            id: notifColumn
            anchors.top: parent.top
            anchors.left: parent.left
            anchors.right: parent.right
            spacing: 8

            Repeater {
                model: root.notifications
                PanelFrame {
                    readonly property bool critical: modelData.urgency === "critical"

                    width: 340
                    implicitHeight: contentCol.implicitHeight + 24 + 2 * gap
                    outerRadius: 18
                    gap: 4
                    accent: critical ? Theme.acentoRojo : Theme.acento

                    Column {
                        id: contentCol
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.top: parent.top
                        anchors.margins: 12
                        anchors.rightMargin: 34
                        spacing: 3

                        Row {
                            spacing: 6
                            Rectangle {
                                anchors.verticalCenter: parent.verticalCenter
                                width: 6
                                height: 6
                                radius: 3
                                color: critical ? Theme.acentoRojo : Theme.acento
                            }
                            Text {
                                text: modelData.app || ""
                                color: critical ? Theme.acentoRojo : Theme.textoSuave
                                font.pixelSize: 10
                                font.weight: Font.DemiBold
                            }
                        }
                        Text {
                            text: modelData.summary || ""
                            color: Theme.texto
                            font.pixelSize: 13
                            font.weight: Font.Bold
                            width: parent.width
                            wrapMode: Text.WordWrap
                        }
                        Text {
                            text: modelData.body || ""
                            color: Theme.textoSuave
                            font.pixelSize: 12
                            width: parent.width
                            wrapMode: Text.WordWrap
                            visible: (modelData.body || "") !== ""
                        }
                        Rectangle {
                            visible: (modelData.progress || -1) >= 0
                            width: parent.width
                            height: 4
                            radius: 2
                            color: Theme.seleccion

                            Rectangle {
                                width: parent.width * (modelData.progress || 0) / 100
                                height: parent.height
                                radius: 2
                                color: critical ? Theme.acentoRojo : Theme.acento
                            }
                        }
                    }

                    // Botón cerrar
                    Rectangle {
                        width: 22
                        height: 22
                        radius: 8
                        anchors.top: parent.top
                        anchors.right: parent.right
                        anchors.margins: 8
                        color: closeArea.pressed ? Theme.seleccion
                             : closeArea.containsMouse ? Theme.hover : "transparent"
                        Behavior on color { ColorAnimation { duration: Theme.animFast } }

                        Text {
                            anchors.centerIn: parent
                            text: "✕"
                            color: closeArea.containsMouse ? Theme.texto : Theme.textoSuave
                            font.pixelSize: 12
                        }

                        MouseArea {
                            id: closeArea
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: {
                                closeProc.command = ["md", "notify", "close", String(modelData.id)]
                                closeProc.running = true
                            }
                        }
                    }
                }
            }
        }
    }

    Process {
        id: closeProc
    }
    Process {
        id: closeAllProc
        command: ["md", "notify", "dismiss"]
    }
}
