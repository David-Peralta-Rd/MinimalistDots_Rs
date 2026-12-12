pragma Singleton
import QtQuick
import "." as Local

QtObject {
    property Local.Palette palette: Local.Palette {}

    // Colores base desde la paleta generada.
    readonly property color fondo: palette.fondo
    readonly property color superficie: palette.superficie
    readonly property color seleccion: palette.seleccion
    readonly property color bordeInactivo: palette.bordeInactivo
    readonly property color bordeActivo: palette.bordeActivo
    readonly property color texto: palette.texto
    readonly property color textoSuave: palette.textoSuave
    readonly property color acentoAzul: palette.acentoAzul
    readonly property color acentoVerde: palette.acentoVerde
    readonly property color acentoRojo: palette.acentoRojo
    readonly property color acentoAmarillo: palette.acentoAmarillo
    readonly property color acentoMagenta: palette.acentoMagenta
    readonly property color acentoCian: palette.acentoCian
    readonly property color hover: palette.hover
    readonly property color tarjeta: palette.tarjeta
    readonly property color textoPausado: palette.textoPausado
    readonly property color contrasteClaro: palette.contrasteClaro
    readonly property color contrasteOscuro: palette.contrasteOscuro
    readonly property color overlay: palette.overlay

    // Acento principal de la interfaz (el azul del selector de wallpaper).
    // Cambiar esta línea recolorea todos los paneles.
    readonly property color acento: acentoAzul

    // Geometría compartida.
    readonly property int radiusPill: 20
    readonly property int radiusCard: 12
    readonly property int borderWidth: 1
    readonly property int spacingSmall: 4
    readonly property int spacingMedium: 8

    // Marco doble: borde exterior + panel interior flotante.
    // Radios concéntricos: interior = exterior - separación, y
    // control = interior - padding. Así todas las curvas comparten centro.
    readonly property int radiusFrame: 24                       // borde exterior
    readonly property int frameGap: 6                           // hueco entre bordes
    readonly property int radiusInner: radiusFrame - frameGap   // 18, panel flotante
    readonly property int framePad: 10                          // margen dentro del panel
    readonly property int radiusControl: radiusInner - framePad // 8, botones y campos

    // Animaciones compartidas.
    readonly property int animFast: 120
    readonly property int animNormal: 160

    // Color con transparencia: Theme.alpha(Theme.acentoVerde, 0.3)
    function alpha(c, a) { return Qt.rgba(c.r, c.g, c.b, a) }

    // Tipografía compartida.
    readonly property string fontFamily: "monospace"
    readonly property int fontSizeSmall: 12
    readonly property int fontSizeNormal: 14
    readonly property int fontSizeLarge: 18
    readonly property int fontWeightNormal: Font.Medium
    readonly property int fontWeightBold: Font.Bold
}