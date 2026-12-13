# tasks — __PROJECT__

Lanzar:
- [DELEGAR]: `tools/tarea.sh Txx` (elige modelo y esfuerzo por Nivel al arrancar; no cambies de modelo dentro de la sesión).
- [GUIADA]: `claude --model opus --effort high` (o sonnet si el Nivel lo permite) y dentro `/guiada Txx`. No usar `claude -p`: necesita tus respuestas.

Etiquetas: **[GUIADA]** = crítica (diseño, seguridad, base de datos); la ejecuta el agente explicando cada paso, yo decido, la veo funcionar y confirmo que la entiendo. **[DELEGAR]** = mecánica; la hace el agente y yo reviso el diff.
Cada tarea: menos de 2 horas, toca un solo módulo y como máximo 3 archivos fuente más sus pruebas y documentos.

| ID | Hito | Tipo | Nivel | Depende | Módulo | Título | Estado |
|----|------|------|-------|---------|--------|--------|--------|
| T01 | 0 | [GUIADA] | 3 | — | — | Activar el esqueleto andante desde la terminal de Claude Code | pendiente |
| T02 | 0 | [GUIADA] | 3 | T01 | — | Revisar entrypoints, Dockerfiles, cli.py, lockfile y amenazas | pendiente |

Convenciones:
- Nivel 1 (mecánica): esquemas, CRUD sobre un patrón existente, ajustes de Docker, refactors acotados, documentos de unidad. Haiku, esfuerzo bajo.
- Nivel 2 (estándar): casos de uso con reglas de negocio, endpoints, vistas. Sonnet, esfuerzo medio.
- Nivel 3 (crítica): autenticación, pagos, secretos, migraciones destructivas, permisos, unsafe, concurrencia en Rust, primera función nativa. Opus, esfuerzo alto. Siempre [GUIADA] en el núcleo.
- Las tarjetas completas viven en `docs/tasks/Txx.md`. Las tareas del hito 1 son las primeras que se detallan; el resto va en el índice con una línea de contrato.
- Ninguna tarea depende de una [GUIADA] que no haya confirmado.
- La verificación del agente es un solo comando no interactivo (código de salida 0 = ok), sin navegador ni red.

## Detalla Txx
Para generar una tarjeta completa, pide `Detalla Txx` al agente. Campos mínimos:
- Objetivo en una frase y por qué existe.
- Depende: Txx (o nada).
- Módulo dueño y archivos que toca (rutas con prefijo `src/`), incluidos los `.md`.
- Contrato: firma exacta o endpoint, entradas, salidas, errores, invariantes.
- Leer antes: rutas y secciones exactas.
- Pruebas de aceptación: ruta del archivo de pruebas y casos.
- Verificación (agente): un comando no interactivo.
- Documentación a actualizar: archivos exactos.
- Revisión humana: lo que solo el humano puede decidir o comprobar (vacío si no hay).
