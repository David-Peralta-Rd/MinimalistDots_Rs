import QtQuick
import "."

// Tarjeta con doble borde (el interior queda dentro de los límites, sin recortes).
// Para paneles nuevos usa PanelFrame; esta se mantiene por compatibilidad.
Rectangle {
    id: root

    property int softRadius: Theme.radiusCard
    property color softColor: Theme.fondo
    property color softBorder: Theme.bordeInactivo
    property color softGlow: Qt.rgba(softBorder.r, softBorder.g, softBorder.b, 0.35)

    radius: softRadius
    color: softColor
    border.width: 1
    border.color: softBorder
    antialiasing: true
    smooth: true

    // Segundo borde flotante, concéntrico (radio = exterior - 4).
    Rectangle {
        anchors.fill: parent
        anchors.margins: 4
        radius: Math.max(0, root.softRadius - 4)
        color: "transparent"
        border.width: 1
        border.color: root.softGlow
        antialiasing: true
        smooth: true
        z: -1
    }
}
