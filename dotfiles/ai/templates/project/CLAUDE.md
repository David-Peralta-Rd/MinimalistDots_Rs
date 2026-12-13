@AGENTS.md

# Notas específicas de Claude Code

## Sesiones
- Una sesión por tarea. Al cambiar de tarea o módulo usa `/clear` (cuesta 0), no `/compact`.
- Sigue la secuencia del modo delegado o del comando invocado; no releas SPEC.md entero.
- En sesión interactiva, si la tarea toca más de 2 archivos, usa el modo plan (Shift+Tab) antes de editar.

## Caché (no la rompas a mitad de tarea)
- Modelo y esfuerzo se eligen AL ARRANCAR, según el Nivel de `tasks.md` (lo hace `tools/tarea.sh`):
  Nivel 1 → `--model haiku --effort low` · Nivel 2 → `--model sonnet --effort medium` · Nivel 3 → `--model opus --effort high` (solo si Sonnet no basta).
- No uses `/model`, `/fast` ni conectes o quites servidores MCP a mitad de tarea: cada cambio relee toda la conversación sin caché. Si hace falta otro modelo, termina y abre sesión nueva.
- Editar CLAUDE.md o AGENTS.md durante la sesión no tiene efecto hasta `/clear`.
- Un solo agente secuencial; sin subagentes salvo petición explícita (cada uno arranca sin la caché de esta sesión).

## Compact instructions
Al compactar conserva solo: ID de la tarea, archivos tocados, decisiones tomadas, comandos de verificación y su último resultado, errores pendientes. Descarta salidas de comandos y contenido de archivos ya leídos.
