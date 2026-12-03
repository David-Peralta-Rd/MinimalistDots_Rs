---
description: Crea un nuevo modulo adaptado a la arquitectura del proyecto
argument-hint: <nombre>
---

Ejecuta `uv run nuevo-modulo $ARGUMENTS` (o `python tools/nuevo_modulo.py $ARGUMENTS`).

El comando usa las plantillas generadas por bootstrap en `docs/templates/module/`
y registra el modulo en `ARCHITECTURE.md`.

Luego corre `docs-check` y el humo de importacion. No hagas commit.
