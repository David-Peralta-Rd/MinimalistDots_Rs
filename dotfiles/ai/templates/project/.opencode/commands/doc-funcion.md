---
description: Documenta una función, clase o cambio reciente usando la plantilla unidad.md
agent: build
---

Revisa los cambios recientes (o el archivo indicado) y crea/actualiza su documentación `.md` siguiendo estrictamente `docs/templates/unidad.md`.

Asegúrate de incluir, con el nivel de detalle necesario (sin límite artificial de líneas; la documentación debe ser autocontenida para que futuras sesiones entiendan la pieza sin releer el código):

1. Qué hace la función/módulo/clase y por qué existe.
2. **Ubicación y consumidores:** ruta exacta del código, dónde corre (runtime/Studio) y quién lo llama.
3. **Dependencias:** qué archivos, servicios, módulos o eventos invoca.
4. **Contrato:** entradas (tipos/rangos), salidas, errores, invariantes.
5. **Constantes, estado y configuración** relevantes.
6. **Flujo de conexiones** (paso a paso) con el resto del sistema.
7. Un ejemplo mínimo de uso y qué errores puede lanzar.
8. Notas de implementación y cosas que NO hacer al modificar.

No hagas commit.
