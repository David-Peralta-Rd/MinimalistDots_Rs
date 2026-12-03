@AGENTS.md

# Notas específicas de Claude Code
- Usa el modo plan antes de tocar más de dos archivos.
- Una sesión limpia por tarea: relee SPEC.md y tasks.md al empezar.

## Ahorro de contexto (plan con límites)
- Un solo agente secuencial; sin subagentes paralelos salvo petición explícita.
- Enruta por el Nivel de `tasks.md`: Nivel 1 → modelo ligero (Haiku), Nivel 2 → estándar (Sonnet), Nivel 3 → fuerte (Opus, solo si Sonnet no basta: consume mucha cuota). Por defecto Sonnet; cambia con `/model`.
- Mantén activos solo los servidores MCP necesarios para la tarea y usa `/clear` al cambiar de módulo o herramienta.
