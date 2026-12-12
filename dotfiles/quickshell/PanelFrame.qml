import QtQuick
import "."

// Marco doble: borde exterior fino + panel interior "flotante".
// Los radios son concéntricos (interior = exterior - separación), de modo que
// el hueco entre ambos bordes es constante en las esquinas.
// Todo lo que se declare dentro de un PanelFrame va al panel interior.
Item {
    id: root

    property color accent: Theme.acento
    property bool active: true            // true: borde con acento; false: apagado
    property color outerColor: Theme.fondo
    property color innerColor: Theme.tarjeta
    property int outerRadius: Theme.radiusFrame
    property int gap: Theme.frameGap
    property bool floating: true          // sombra suave bajo el panel interior
    readonly property int innerRadius: Math.max(0, outerRadius - gap)

    property color outerBorderColor: active ? Theme.alpha(accent, 0.38)
                                            : Theme.alpha(Theme.bordeInactivo, 0.6)
    property color innerBorderColor: active ? accent : Theme.bordeInactivo

    property alias hovered: hover.hovered
    property alias inner: panel
    default property alias content: panel.data

    HoverHandler { id: hover }

    // Entrada común para todos los paneles.
    ParallelAnimation {
        id: appear
        running: true
        NumberAnimation { target: visual; property: "opacity"; from: 0; to: 1
                          duration: Theme.animNormal; easing.type: Easing.OutCubic }
        NumberAnimation { target: visual; property: "scale"; from: 0.97; to: 1
                          duration: Theme.animNormal; easing.type: Easing.OutCubic }
    }
    onVisibleChanged: if (visible) appear.restart()

    Item {
        id: visual
        anchors.fill: parent
        transformOrigin: Item.Center

        // Borde exterior
        Rectangle {
            anchors.fill: parent
            radius: root.outerRadius
            color: root.outerColor
            border.width: 1
            border.color: root.outerBorderColor
            antialiasing: true
            Behavior on border.color { ColorAnimation { duration: Theme.animFast } }
        }

        // Sombra suave para que el panel interior se sienta flotante
        Rectangle {
            visible: root.floating
            x: root.gap
            y: root.gap + 2
            width: parent.width - 2 * root.gap
            height: parent.height - 2 * root.gap
            radius: root.innerRadius
            color: Qt.rgba(0, 0, 0, 0.25)
            antialiasing: true
        }

        // Panel interior flotante
        Rectangle {
            id: panel
            anchors.fill: parent
            anchors.margins: root.gap
            radius: root.innerRadius
            color: root.innerColor
            border.width: 1
            border.color: root.innerBorderColor
            antialiasing: true
            Behavior on border.color { ColorAnimation { duration: Theme.animFast } }
        }
    }
}
