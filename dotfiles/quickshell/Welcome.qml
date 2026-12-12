import QtQuick
import QtQuick.Layouts
import QtQuick.Controls
import Quickshell
import Quickshell.Io
import Quickshell.Wayland
import "."

ShellRoot {
    id: root

    property string title: Quickshell.env("MD_WELCOME_TITLE") || "MinimalistDots_Rs"
    property string subtitle: Quickshell.env("MD_WELCOME_SUBTITLE") || ""
    property string labelChangelog: Quickshell.env("MD_WELCOME_CHANGELOG") || ""
    property string labelLanguage: Quickshell.env("MD_WELCOME_LANGUAGE") || "Idioma"
    property string labelBinds: Quickshell.env("MD_WELCOME_BINDS") || "Atajos"
    property string labelGithub: Quickshell.env("MD_WELCOME_GITHUB") || "GitHub"
    property string labelToggle: Quickshell.env("MD_WELCOME_TOGGLE") || "Bienvenida"
    property string labelExit: Quickshell.env("MD_WELCOME_EXIT") || "Salir"
    property string githubUrl: Quickshell.env("MD_WELCOME_GITHUB_URL") || ""
    property bool bienvenidaOn: (Quickshell.env("MD_WELCOME_BIENVENIDA") || "true") === "true"
    property var changelog: (labelChangelog || "").split("\n")

    Shortcut {
        sequence: "Escape"
        onActivated: Qt.quit()
    }

    PanelWindow {
        implicitWidth: 760
        implicitHeight: 600
        color: "transparent"

        anchors.top: true
        anchors.left: true
        margins.top: (screen ? Math.round((screen.height - implicitHeight) / 2) : 0)
        margins.left: (screen ? Math.round((screen.width - implicitWidth) / 2) : 0)

        WlrLayershell.namespace: "md.welcome"
        WlrLayershell.layer: WlrLayer.Overlay
        WlrLayershell.keyboardFocus: WlrKeyboardFocus.OnDemand

        PanelFrame {
            anchors.fill: parent

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 22
                spacing: 14

                Text {
                    Layout.fillWidth: true
                    text: root.title
                    color: Theme.acento
                    font.pixelSize: 32
                    font.weight: Font.ExtraBold
                    horizontalAlignment: Text.AlignHCenter
                }

                Text {
                    Layout.fillWidth: true
                    text: root.subtitle
                    color: Theme.texto
                    font.pixelSize: 14
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                }

                Text {
                    text: "📦 Novedades"
                    color: Theme.texto
                    font.pixelSize: 16
                    font.weight: Font.Bold
                }

                // Novedades: panel hundido, sin tercer borde de acento
                Rectangle {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    radius: Theme.radiusControl + 2
                    color: Theme.superficie
                    border.width: 1
                    border.color: Theme.alpha(Theme.bordeInactivo, 0.7)

                    ScrollView {
                        id: changelogView
                        anchors.fill: parent
                        anchors.margins: 12
                        clip: true
                        ScrollBar.vertical: SlimScrollBar {}

                        Column {
                            width: changelogView.availableWidth
                            spacing: 6
                            Repeater {
                                model: root.changelog
                                Text {
                                    width: parent.width
                                    text: modelData
                                    color: Theme.texto
                                    font.pixelSize: 13
                                    wrapMode: Text.Wrap
                                }
                            }
                        }
                    }
                }

                Row {
                    Layout.alignment: Qt.AlignHCenter
                    spacing: 10

                    ActionButton {
                        height: 34
                        text: "🌐 " + root.labelLanguage
                        onClicked: langProc.running = true
                    }
                    ActionButton {
                        height: 34
                        text: "⌨️ " + root.labelBinds
                        onClicked: bindsProc.running = true
                    }
                    ActionButton {
                        height: 34
                        text: "🐙 " + root.labelGithub
                        onClicked: githubProc.running = true
                    }
                    ActionButton {
                        height: 34
                        text: root.bienvenidaOn ? root.labelToggle : root.labelToggle
                        onClicked: toggleProc.running = true
                    }
                    ActionButton {
                        height: 34
                        text: "🚪 " + root.labelExit
                        onClicked: Qt.quit()
                    }
                }
            }
        }
    }

    Process {
        id: langProc
        command: ["md", "language"]
    }
    Process {
        id: bindsProc
        command: ["md", "binds"]
    }
    Process {
        id: githubProc
        command: ["xdg-open", root.githubUrl]
    }
    Process {
        id: toggleProc
        command: ["md", "welcome", "--toggle"]
        onExited: Qt.quit()
    }
}