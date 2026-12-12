import QtQuick
import QtQuick.Controls
import "."

// Barra de desplazamiento fina que respeta la paleta.
ScrollBar {
    id: root
    policy: ScrollBar.AsNeeded
    implicitWidth: 6

    contentItem: Rectangle {
        implicitWidth: 4
        radius: 2
        color: Theme.alpha(Theme.texto, root.pressed ? 0.55 : 0.28)
    }
    background: Item {}
}
