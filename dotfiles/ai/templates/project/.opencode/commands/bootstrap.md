---
description: Ejecuta project-architect con REQUIREMENTS.md y activa skills derivadas
agent: plan
---

Lee `REQUIREMENTS.md` y ejecuta el skill `project-architect`.

Si faltan datos, pídelos brevemente y actualiza `REQUIREMENTS.md`.

Luego, **en secuencia y con un solo agente** (sin subagentes ni tareas en paralelo), sin narrar entre pasos:
1. Ejecuta `project-architect`: genera o actualiza `SPEC.md`, ADRs, `ARCHITECTURE.md`, datos, seguridad, árbol `src/` y `tasks.md`.
2. Genera el esqueleto y el generador de módulos (ver abajo).
3. Usa `tdd` para definir y escribir solo el primer test de aceptación.
4. Corre una sola pasada de verificación rápida (ver abajo).
5. Informe final (máx. 10 líneas): archivos creados por grupo, resultado de la verificación, supuestos y la siguiente tarea. Sin pegar contenido de los archivos generados.

`improve-codebase-architecture` y `code-review` NO se ejecutan en `/bootstrap` (lanzan subagentes pesados en paralelo). Son comandos opcionales y manuales para cierre de hitos; menciónalos solo como siguiente paso sugerido.

## Generar escalabilidad (nuevo-modulo)

Tras definir la arquitectura y stack, genera el generador de módulos adaptado:

1. Crea/ajusta `tools/nuevo_modulo.py` (scaffold ya provisto) para el stack elegido (rutas `src/` vs `crates/`, plantillas).
2. Crea plantillas de módulo en `docs/templates/module/<stack>/` (python/rust/hybrid) basadas en las convenciones decididas (interfaz pública, tests, docs).
3. Registra el entrypoint en `pyproject.toml`:
   ```toml
   [project.scripts]
   nuevo-modulo = "tools.nuevo_modulo:main"
   ```
   (o equivalente para el stack) para que `uv run nuevo-modulo NOMBRE` funcione.
4. Documenta el comando en `AGENTS.md` (Comandos y Skills).
5. Prueba solo `uv run nuevo-modulo --help` (la verificación completa va en la pasada rápida final).

No hagas commit.

## Verificación rápida (una sola pasada)

Ejecuta UN comando encadenado con `&&` y salida corta (`-q`, `--tb=short`), sin bucles de 2–3 revisiones:

`docs-check --write && <linter de dependencias de módulos> && <humo de importación> && docker compose config -q` (y `-f docker-compose.dev.yml config -q` si existe)

Cubre: módulos con `public.py`/`public.ts` sin imports cruzados no declarados en `ARCHITECTURE.md`; sin `utils/`, `helpers/`, `common/`; Dockerfiles y compose coherentes dev/prod; conexiones desde `kernel/settings.py` sin imports rotos.

- Si algo falla, corrige y reejecuta solo el paso fallido; no repitas lo que ya pasó. Máximo 2 reintentos.
- Si persiste, PARA y reporta el comando exacto y su salida, sin forzar el cierre.
- No hagas commit.
