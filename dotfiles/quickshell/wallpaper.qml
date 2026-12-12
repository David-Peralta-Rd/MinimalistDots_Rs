import QtQuick
import QtQuick.Layouts
import "."
import QtQuick.Controls
import Quickshell
import Quickshell.Io
import Quickshell.Wayland

ShellRoot {
    id: root

    property var wallpapers: []
    property var filteredWallpapers: []
    property string selectedPath: ""
    property string titleText: Quickshell.env("MD_WALLPAPER_TITLE") || "Fondos de pantalla"
    property string searchPlaceholder: Quickshell.env("MD_WALLPAPER_SEARCH") || "Buscar fondo…"
    property string searchText: ""

    function updateFilter() {
        if (searchText === "") { filteredWallpapers = wallpapers; return }
        var q = searchText.toLowerCase()
        var out = []
        for (var i = 0; i < wallpapers.length; i++) {
            var w = wallpapers[i]
            if ((w.name || "").toLowerCase().indexOf(q) >= 0) out.push(w)
        }
        filteredWallpapers = out
    }
    property string mdBin: Quickshell.env("HOME") + "/.local/bin/md"

    Process {
        id: proc
        command: [root.mdBin, "wallpaper", "--json"]
        running: true
        stdout: StdioCollector {
            onStreamFinished: {
                try {
                    const d = JSON.parse(text)
                    root.wallpapers = d.items || []
                    if (d.title) root.titleText = d.title
                    if (d.search) root.searchPlaceholder = d.search
                    root.updateFilter()
                }
                catch (e) { console.log("parse error", e) }
            }
        }
    }

    Process {
        id: applyProc
        running: false
    }

    // Paleta normal (sin espejo)
    readonly property color cFondo: Theme.fondo
    readonly property color cTarjeta: Theme.tarjeta
    readonly property color cSuperficie: Theme.superficie
    readonly property color cHover: Theme.hover
    readonly property color cSeleccion: Theme.seleccion
    readonly property color cBorde: Theme.seleccion
    readonly property color cBordeFuerte: Theme.bordeInactivo
    readonly property color cTexto: Theme.texto
    readonly property color cTextoSuave: Theme.textoSuave
    readonly property color cAcento: Theme.acento

    onWallpapersChanged: updateFilter()
    onSearchTextChanged: updateFilter()

    PanelWindow {
        id: win
        anchors { top: true; left: true }
        margins.top: Math.max(0, (screen ? (screen.height - implicitHeight) / 2 : 0))
        margins.left: Math.max(0, (screen ? (screen.width - implicitWidth) / 2 : 0))
        implicitWidth: 720
        implicitHeight: 560
        color: "transparent"

        WlrLayershell.namespace: "md-wallpaper"
        WlrLayershell.layer: WlrLayer.Top
        WlrLayershell.keyboardFocus: WlrKeyboardFocus.Exclusive

        Timer {
            interval: 100
            running: true
            repeat: false
            onTriggered: searchField.forceActiveFocus()
        }

        // Clic fuera cierra
        MouseArea {
            anchors.fill: parent
            onClicked: Qt.quit()
        }

        // Tarjeta principal
        PanelFrame {
            id: card
            z: 1
            anchors.centerIn: parent
            width: 680
            height: 520
            accent: root.cAcento
            focus: true
            Keys.onEscapePressed: Qt.quit()
            Component.onCompleted: searchField.forceActiveFocus()

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: Theme.framePad + 4
                spacing: 12

                // Cabecera
                Item {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 36

                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.left: parent.left
                        text: root.titleText
                        color: root.cTexto
                        font.pixelSize: 18
                        font.weight: Font.Bold
                        elide: Text.ElideRight
                        width: parent.width - 48
                    }

                    Rectangle {
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.right: parent.right
                        width: 28
                        height: 28
                        radius: Theme.radiusControl
                        color: closeMa.containsMouse ? root.cHover : "transparent"
                        border.width: 1
                        border.color: closeMa.containsMouse ? root.cBordeFuerte : "transparent"
                        Behavior on color { ColorAnimation { duration: Theme.animFast } }
                        Text {
                            anchors.centerIn: parent
                            text: "✕"
                            color: root.cTextoSuave
                            font.pixelSize: 15
                            font.weight: Font.Medium
                        }
                        MouseArea {
                            id: closeMa
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: Qt.quit()
                        }
                    }
                }

                // Buscador
                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 38
                    radius: Theme.radiusControl
                    color: root.cSuperficie
                    border.width: 1
                    border.color: searchField.activeFocus ? root.cAcento : root.cBorde
                    Behavior on border.color { ColorAnimation { duration: Theme.animFast } }

                    Row {
                        anchors.fill: parent
                        anchors.leftMargin: 12
                        anchors.rightMargin: 12
                        spacing: 8

                        Text {
                            anchors.verticalCenter: parent.verticalCenter
                            text: "🔍"
                            color: root.cTextoSuave
                            font.pixelSize: 13
                        }
                        TextField {
                            id: searchField
                            anchors.verticalCenter: parent.verticalCenter
                            width: parent.width - 28
                            placeholderText: root.searchPlaceholder
                            color: Theme.texto
                            placeholderTextColor: Theme.textoSuave
                            font.pixelSize: 13
                            background: null
                            onTextChanged: root.searchText = text
                            Keys.onEscapePressed: Qt.quit()
                        }
                    }
                }

                // Grid de miniaturas
                Item {
                    Layout.fillWidth: true
                    Layout.fillHeight: true

                    GridView {
                        id: grid
                        anchors.fill: parent
                        cellWidth: grid.width > 0 ? Math.floor(grid.width / 4) : 150
                        cellHeight: 128
                        clip: true
                        boundsBehavior: Flickable.StopAtBounds
                        model: root.filteredWallpapers

                        delegate: Rectangle {
                            readonly property bool isSelected: modelData.path === root.selectedPath

                            width: grid.cellWidth - 6
                            height: 120
                            x: 3
                            radius: Theme.radiusControl + 2
                            color: cardMa.containsMouse ? root.cHover : root.cSuperficie
                            border.width: isSelected ? 2 : 1
                            border.color: isSelected ? root.cAcento : root.cBorde
                            Behavior on color { ColorAnimation { duration: Theme.animFast } }
                            Behavior on border.color { ColorAnimation { duration: Theme.animFast } }

                            Column {
                                anchors.centerIn: parent
                                spacing: 6

                                Rectangle {
                                    width: 124
                                    height: 80
                                    radius: Theme.radiusControl - 2
                                    color: "#0a0a0a"
                                    clip: true
                                    border.width: 1
                                    border.color: root.cBorde

                                    Image {
                                        anchors.fill: parent
                                        source: "file://" + (modelData.thumb || modelData.path || "")
                                        fillMode: Image.PreserveAspectCrop
                                        smooth: true
                                        asynchronous: true
                                    }
                                }

                                Text {
                                    width: 124
                                    text: modelData.name || ""
                                    color: root.cTextoSuave
                                    font.pixelSize: 9
                                    elide: Text.ElideMiddle
                                    horizontalAlignment: Text.AlignHCenter
                                }
                            }

                            MouseArea {
                                id: cardMa
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: {
                                    root.selectedPath = modelData.path || ""
                                    applyProc.command = [root.mdBin, "wallpaper", "--apply", modelData.path || ""]
                                    applyProc.running = true
                                }
                            }
                        }

                        ScrollBar.vertical: SlimScrollBar {}
                    }

                    Text {
                        anchors.centerIn: parent
                        visible: root.filteredWallpapers.length === 0
                        text: "Sin resultados"
                        color: root.cTextoSuave
                        font.pixelSize: 12
                    }
                }
            }
        }
    }
}
