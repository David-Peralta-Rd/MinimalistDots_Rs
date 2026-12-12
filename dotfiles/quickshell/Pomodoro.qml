import QtQuick
import QtQuick.Controls
import Quickshell
import Quickshell.Io
import Quickshell.Wayland
import "."

ShellRoot {
    id: root

    property int focusSec: parseInt(Quickshell.env("MD_POMODORO_FOCUS") || "1500")
    property int breakSec: parseInt(Quickshell.env("MD_POMODORO_BREAK") || "300")
    property int sessions: parseInt(Quickshell.env("MD_POMODORO_SESSIONS") || "4")

    property string focusLabel: Quickshell.env("MD_POMODORO_FOCUS_LABEL") || "Concentración"
    property string breakLabel: Quickshell.env("MD_POMODORO_BREAK_LABEL") || "☕  Hora de descansar"
    property string pausedLabel: Quickshell.env("MD_POMODORO_PAUSED_LABEL") || "⏸  En pausa"
    property string pauseLabel: Quickshell.env("MD_POMODORO_PAUSE_LABEL") || "❚❚ Pausar"
    property string resumeLabel: Quickshell.env("MD_POMODORO_RESUME_LABEL") || "▶ Reanudar"
    property string restartLabel: Quickshell.env("MD_POMODORO_RESTART_LABEL") || "↻ Reiniciar"
    property string closeLabel: Quickshell.env("MD_POMODORO_CLOSE_LABEL") || "✕ Detener"
    property string minimizeLabel: Quickshell.env("MD_POMODORO_MINIMIZE_LABEL") || "▾ Minimizar"
    property string tipLabel: Quickshell.env("MD_POMODORO_TIP_LABEL") || "Levántate, estírate y mira a lo lejos."
    property string completedLabel: Quickshell.env("MD_POMODORO_COMPLETED_LABEL") || "Pomodoro completado"

    property int currentSession: 1
    property int remaining: focusSec
    property string phase: "focus" // focus | break
    property bool paused: false
    property bool finished: false
    property bool collapsed: false
    property bool workHovered: false

    property int pct: phase === "focus"
        ? Math.round((remaining / focusSec) * 100)
        : Math.round((remaining / breakSec) * 100)

    onPhaseChanged: collapsed = false

    Shortcut {
        sequence: "Escape"
        onActivated: { stopProc.running = true }
    }

    function mmss(s) {
        var m = Math.floor(s / 60)
        var sec = s % 60
        return (m < 10 ? "0" : "") + m + ":" + (sec < 10 ? "0" : "") + sec
    }

    function tick() {
        if (paused || finished) return
        if (remaining > 0) {
            remaining--
            if (remaining === 0) phaseComplete()
        }
    }

    function phaseComplete() {
        soundProc.running = true
        if (phase === "focus") {
            phase = "break"
            remaining = breakSec
            notifyProc.command = ["notify-send", "Pomodoro", root.breakLabel]
            notifyProc.running = true
        } else {
            currentSession++
            if (currentSession > sessions) {
                finished = true
                notifyProc.command = ["notify-send", "Pomodoro", root.completedLabel]
                notifyProc.running = true
                Qt.quit()
                return
            }
            phase = "focus"
            remaining = focusSec
            notifyProc.command = ["notify-send", "Pomodoro", root.focusLabel]
            notifyProc.running = true
        }
    }

    function restart() {
        remaining = (phase === "focus" ? focusSec : breakSec)
    }

    Timer {
        interval: 1000
        running: true
        repeat: true
        onTriggered: root.tick()
    }

    // ---------- tarjeta pequeña (concentración o descanso minimizado) ----------
    PanelWindow {
        visible: root.phase === "focus" || root.collapsed
        implicitWidth: 124
        implicitHeight: 64
        color: "transparent"

        anchors.bottom: true
        anchors.left: true
        margins.bottom: 10
        margins.left: (screen ? Math.round((screen.width - implicitWidth) / 2) : 0)

        WlrLayershell.namespace: "md.pomodoro.small"
        WlrLayershell.layer: WlrLayer.Overlay
        WlrLayershell.keyboardFocus: WlrKeyboardFocus.None
        WlrLayershell.exclusiveZone: 0

        PanelFrame {
            anchors.fill: parent
            outerRadius: 18
            gap: 4
            active: !root.paused
            opacity: root.workHovered ? 1.0 : 0.3
            Behavior on opacity { NumberAnimation { duration: 150 } }
            onHoveredChanged: root.workHovered = hovered

            Row {
                anchors.fill: parent
                anchors.margins: 6
                spacing: 6

                Column {
                    width: parent.width - 20 - parent.spacing
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 3

                    Text {
                        width: parent.width
                        text: root.mmss(root.remaining)
                        color: root.paused ? Theme.textoSuave : Theme.texto
                        font.family: Theme.fontFamily
                        font.pixelSize: 15
                        font.weight: Font.Bold
                        horizontalAlignment: Text.AlignHCenter
                    }

                    Text {
                        width: parent.width
                        text: root.currentSession + "/" + root.sessions
                        color: Theme.textoSuave
                        font.pixelSize: 10
                        font.weight: Font.Bold
                        horizontalAlignment: Text.AlignHCenter
                    }

                    Rectangle {
                        width: parent.width
                        height: 3
                        radius: 2
                        color: Theme.seleccion

                        Rectangle {
                            width: parent.width * root.pct / 100
                            height: parent.height
                            radius: 2
                            color: Theme.acentoRojo
                        }
                    }
                }

                Column {
                    width: 20
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 3

                    SoftButton {
                        width: 20
                        height: 12
                        softRadius: 4
                        softColor: pa.containsMouse ? Theme.seleccion : "transparent"

                        Text {
                            anchors.centerIn: parent
                            text: root.paused ? "▶" : "❚❚"
                            color: Theme.texto
                            font.pixelSize: 7
                        }

                        MouseArea {
                            id: pa
                            anchors.fill: parent
                            hoverEnabled: true
                            onClicked: root.paused = !root.paused
                        }
                    }

                    SoftButton {
                        width: 20
                        height: 12
                        softRadius: 4
                        softColor: ra.containsMouse ? Theme.seleccion : "transparent"

                        Text {
                            anchors.centerIn: parent
                            text: "↻"
                            color: Theme.texto
                            font.pixelSize: 8
                        }

                        MouseArea {
                            id: ra
                            anchors.fill: parent
                            hoverEnabled: true
                            onClicked: root.restart()
                        }
                    }

                    SoftButton {
                        width: 20
                        height: 12
                        softRadius: 4
                        softColor: sa.containsMouse ? Theme.seleccion : "transparent"

                        Text {
                            anchors.centerIn: parent
                            text: "✕"
                            color: Theme.texto
                            font.pixelSize: 7
                        }

                        MouseArea {
                            id: sa
                            anchors.fill: parent
                            hoverEnabled: true
                            onClicked: { stopProc.running = true }
                        }
                    }
                }
            }
        }
    }

    // ---------- tarjeta grande (descanso) ----------
    PanelWindow {
        visible: root.phase === "break" && !root.collapsed
        implicitWidth: 500
        implicitHeight: 320
        color: "transparent"

        anchors.top: true
        anchors.left: true
        margins.top: (screen ? Math.round((screen.height - implicitHeight) / 2) : 0)
        margins.left: (screen ? Math.round((screen.width - implicitWidth) / 2) : 0)

        WlrLayershell.namespace: "md.pomodoro.break"
        WlrLayershell.layer: WlrLayer.Overlay
        WlrLayershell.keyboardFocus: WlrKeyboardFocus.None
        WlrLayershell.exclusiveZone: 0

        PanelFrame {
            anchors.fill: parent
            outerRadius: 28
            gap: 8
            active: !root.paused

            Column {
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                anchors.margins: 22
                spacing: 8

                Text {
                    width: parent.width
                    text: root.paused ? root.pausedLabel : root.breakLabel
                    color: root.paused ? Theme.textoSuave : Theme.acentoRojo
                    font.pixelSize: 24
                    font.weight: Font.Bold
                    horizontalAlignment: Text.AlignHCenter
                }

                Text {
                    width: parent.width
                    text: root.mmss(root.remaining)
                    color: Theme.texto
                    font.family: Theme.fontFamily
                    font.pixelSize: 72
                    font.weight: Font.Bold
                    horizontalAlignment: Text.AlignHCenter
                }

                Text {
                    width: parent.width
                    text: root.currentSession + "/" + root.sessions
                    color: Theme.textoSuave
                    font.pixelSize: 14
                    horizontalAlignment: Text.AlignHCenter
                }

                Text {
                    width: parent.width
                    text: root.tipLabel
                    color: Theme.textoSuave
                    font.pixelSize: 13
                    horizontalAlignment: Text.AlignHCenter
                }

                Rectangle {
                    width: parent.width
                    height: 6
                    radius: 3
                    color: Theme.seleccion

                    Rectangle {
                        width: parent.width * root.pct / 100
                        height: parent.height
                        radius: 3
                        color: Theme.acentoRojo
                    }
                }

                Row {
                    anchors.horizontalCenter: parent.horizontalCenter
                    spacing: 8

                    ActionButton {
                        width: 104
                        height: 32
                        text: root.paused ? root.resumeLabel : root.pauseLabel
                        onClicked: root.paused = !root.paused
                    }
                    ActionButton {
                        width: 104
                        height: 32
                        text: root.restartLabel
                        onClicked: root.restart()
                    }
                    ActionButton {
                        width: 104
                        height: 32
                        text: root.minimizeLabel
                        onClicked: root.collapsed = true
                    }
                    ActionButton {
                        width: 104
                        height: 32
                        text: root.closeLabel
                        onClicked: { stopProc.running = true }
                    }
                }
            }
        }
    }

    Process { id: soundProc; command: ["md", "pomodoro", "sound"] }
    Process { id: notifyProc }
    Process {
        id: stopProc
        command: ["md", "pomodoro", "stop"]
        onExited: Qt.quit()
    }
}