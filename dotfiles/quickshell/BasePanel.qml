import QtQuick
import Quickshell
import Quickshell.Wayland
import "."

PanelWindow {
    id: root

    property int panelWidth: 80
    property int panelHeight: 40
    property color fillColor: Theme.tarjeta
    property color fillColorEnd: Theme.seleccion
    property color borderColor: Theme.acento
    property int cornerRadius: Theme.radiusPill

    implicitWidth: panelWidth
    implicitHeight: panelHeight
    color: "transparent"

    WlrLayershell.namespace: "md-panel"
    WlrLayershell.layer: WlrLayer.Overlay
    WlrLayershell.keyboardFocus: WlrKeyboardFocus.None

    Rectangle {
        anchors.fill: parent
        radius: root.cornerRadius
        border.width: Theme.borderWidth
        border.color: root.borderColor
        antialiasing: true

        gradient: Gradient {
            orientation: Gradient.Horizontal
            GradientStop { position: 0.0; color: root.fillColor }
            GradientStop { position: 1.0; color: root.fillColorEnd }
        }

        // Anillo interior flotante, concéntrico con el borde exterior.
        Rectangle {
            anchors.fill: parent
            anchors.margins: 3
            radius: Math.max(0, root.cornerRadius - 3)
            color: "transparent"
            border.width: 1
            border.color: Theme.alpha(root.borderColor, 0.4)
            antialiasing: true
        }
    }
}
