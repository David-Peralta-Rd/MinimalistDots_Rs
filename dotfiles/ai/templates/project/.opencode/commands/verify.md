---
description: Verifica estructura, Docker/compose y conexiones en una sola pasada
agent: plan
---

Verifica el proyecto en UNA pasada. No hagas commit. No narres entre comandos.

1. Ejecuta un solo comando encadenado con `&&` y salida corta (`-q`, `--tb=short`):
   `docs-check && <linter de dependencias de módulos> && <humo de importación> && docker compose config -q` (y `-f docker-compose.dev.yml config -q` si existe).
2. Revisa por lectura dirigida (grep/rg, no abras archivos enteros) solo lo que el comando no cubre:
   - sin `utils/`, `helpers/`, `common/`; cada módulo con `public.py`/`public.ts`;
   - `Dockerfile` vs `Dockerfile.dev`: entrypoint, puertos, env y volúmenes coherentes;
   - URLs/puertos/credenciales solo desde `kernel/settings.py`; healthchecks a endpoints reales.
3. Si algo falla: corrige y reejecuta SOLO el paso fallido (máx. 3 intentos). No repitas lo que ya pasó.
4. No levantes servicios (`docker compose up`, incluso `--no-start`) salvo que el humano lo pida.

Informe (máx. 8 líneas): `ESTADO: OK | FALLA`, una línea por sección (estructura, Docker, conexiones) con ok/falla, y para cada falla persistente el comando exacto y la línea de error.
