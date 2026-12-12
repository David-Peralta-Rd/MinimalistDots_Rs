import QtQuick
import "."

// Botón/chip con el estilo del tema. Sustituye a los Button sin estilo.
Rectangle {
    id: root

    property string text: ""
    property color accent: Theme.acento
    property bool selected: false
    property int fontSize: Theme.fontSizeSmall
    readonly property bool hovered: ma.containsMouse
    signal clicked()

    implicitWidth: label.implicitWidth + 24
    implicitHeight: 30
    radius: Theme.radiusControl
    antialiasing: true

    color: selected ? Theme.alpha(accent, 0.16)
         : ma.pressed ? Theme.seleccion
         : hovered ? Theme.hover
         : Theme.superficie
    border.width: 1
    border.color: selected ? accent
                : hovered ? Theme.alpha(accent, 0.6)
                : Theme.bordeInactivo

    Behavior on color { ColorAnimation { duration: Theme.animFast } }
    Behavior on border.color { ColorAnimation { duration: Theme.animFast } }

    Text {
        id: label
        anchors.centerIn: parent
        text: root.text
        color: root.selected ? root.accent : Theme.texto
        font.pixelSize: root.fontSize
        font.weight: Font.Medium
    }

    MouseArea {
        id: ma
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: root.clicked()
    }
}
