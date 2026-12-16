---
trigger: model_decision
description: >-
  Reglas de diseño de interfaces (UI): diseño responsive moderno y bordes
  concéntricos matemáticos con contenedor/borde flotante interior. Aplicar
  siempre que la tarea involucre interfaces, componentes visuales, web, QML o estilos.
---

# Reglas de Diseño de Interfaces (UI)

Aplica estas reglas en **cualquier** tarea que involucre interfaces de usuario (web, desktop, QML, componentes visuales o sistemas de diseño).

## 1. Diseño Responsive (buenas prácticas)
- **Mobile-first y fluido**: construye layouts con `CSS Grid`, `Flexbox`, funciones fluidas (`clamp()`, `min()`, `max()`), unidades relativas (`rem`, `em`, `%`, `dvh`) y `@container` queries cuando el componente deba adaptarse a su contenedor.
- **Sin roturas ni desbordamientos**: garantiza `0` scroll horizontal accidental en cualquier ancho de pantalla o ventana flotante/tiling.
- **Ergonomía y escala**: tipografía legible con escala armónica, espaciado proporcional por breakpoint y áreas interactivas cómodas (`≥ 44px` en pantallas táctiles).

## 2. Bordes Concéntricos Matemáticos (doble marco flotante)
Toda tarjeta, panel, modal, barra o contenedor destacado debe usar una **geometría de bordes concéntricos calculada matemáticamente**, combinando un contenedor exterior (marco) con un borde/superficie flotante interior cuya curvatura acompaña con exactitud la curva externa.

### Fórmula obligatoria
La relación entre el radio exterior ($R_{\text{ext}}$), el relleno ($P$), el grosor del borde exterior ($B$) y el radio interior ($R_{\text{int}}$) es:

$$R_{\text{ext}} = R_{\text{int}} + P + B \quad \Longleftrightarrow \quad R_{\text{int}} = \max(0,\; R_{\text{ext}} - P - B)$$

Si no hay borde exterior ($B = 0$), se simplifica a $R_{\text{int}} = \max(0,\; R_{\text{ext}} - P)$.

### Aplicación práctica
- **Patrón de borde flotante interior (double bezel)**:
  - Contenedor exterior con radio $R_{\text{ext}}$, padding uniforme $P$ (p. ej. `6px`–`10px`), fondo sutil y borde hairline (`1px`) de bajo contraste.
  - Superficie flotante interior con radio exacto $R_{\text{int}}$ derivado de la fórmula, borde sutil propio y separación visual limpia respecto al marco exterior.
- **Anidamiento recursivo**: aplica la misma fórmula en cada nivel interno (marco exterior → tarjeta flotante interior → imágenes, botones, inputs o badges internos).
- **Tokens derivados (nunca números mágicos desconectados)**: calcula los radios desde variables para que la curvatura siga siendo exacta al cambiar el padding en distintos breakpoints:
  ```css
  :root {
    --radius-outer: 24px;
    --frame-pad: 6px;
    --frame-border: 1px;
    --radius-inner: max(0px, calc(var(--radius-outer) - var(--frame-pad) - var(--frame-border)));
  }
  ```
  *(En Tailwind, QML, Rust/Slint, GTK o SwiftUI, aplica la misma relación matemática con constantes o propiedades calculadas.)*

## 3. Qué evitar
- **Nunca** repitas el mismo `border-radius` en un contenedor exterior y en su hijo flotante interior: rompe la concentricidad óptica y genera esquinas pellizcadas.
- **Nunca** uses anchos rígidos en píxeles que rompan el diseño en móvil o ventanas estrechas.
