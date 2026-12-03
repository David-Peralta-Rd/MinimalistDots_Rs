---
description: Documenta un archivo fuente principal o módulo usando la plantilla unidad.md
argument-hint: [archivo o módulo]
---

Revisa los cambios recientes (o el archivo/módulo indicado) y crea/actualiza UN solo `.md` a nivel de **archivo fuente principal o módulo**, siguiendo `docs/templates/unidad.md`. No crees un `.md` por función ni por cambio menor: las funciones públicas complejas van como sección dentro del `.md` del archivo/módulo.

Máximo **80–120 líneas**. Prioriza contratos, conexiones e invariantes sobre prosa extensa:

1. **Propósito:** qué hace y por qué existe (1–3 líneas).
2. **Interfaz pública/contrato:** firmas, entradas (tipos/rangos), salidas, errores.
3. **Dependencias y consumidores:** archivos, módulos, servicios o eventos que invoca y quién lo llama.
4. **Invariantes** y constantes/estado/configuración relevantes.
5. **Qué NO hacer** al modificarlo.
6. Ejemplo mínimo de uso solo si aclara el contrato.

Si el `.md` ya existe, actualiza solo las secciones afectadas.

No hagas commit.

Objetivo indicado (si está vacío, usa los cambios recientes): $ARGUMENTS
