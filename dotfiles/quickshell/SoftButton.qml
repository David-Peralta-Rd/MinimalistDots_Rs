import QtQuick
import "."

// Botón compacto con borde suave. Misma API que antes (softRadius/softColor/softBorder).
Rectangle {
    id: root

    property int softRadius: 4
    property color softColor: "transparent"
    property color softBorder: Theme.alpha(Theme.bordeInactivo, 0.8)
    property color softGlow: Qt.rgba(softBorder.r, softBorder.g, softBorder.b, 0.35)

    radius: softRadius
    color: softColor
    border.width: 1
    border.color: softBorder
    antialiasing: true
    smooth: true

    Behavior on color { ColorAnimation { duration: Theme.animFast } }
}
