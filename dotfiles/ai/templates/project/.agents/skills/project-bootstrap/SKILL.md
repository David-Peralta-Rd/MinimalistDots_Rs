---
name: project-bootstrap
description: >-
  Adapta un proyecto recién creado a una idea o requisito concreto del usuario:
  define módulos necesarios, procesos pesados en Rust, servicios en compose.yaml
  y verifica todas las conexiones antes de empezar a desarrollar.
---

# Project Bootstrap (Antigravity)

Usa este skill cuando el proyecto acaba de crearse con `ai-new` y el usuario describe
qué quiere construir.

## Flujo

1. **Alinear el alcance (corto, sin burocracia)**:
   - Si el objetivo es ambiguo, pregunta solo las decisiones clave (entradas/salidas,
     servicios externos como Postgres/Redis/API y qué procesos irán en `crates/core/`).
2. **Definir fronteras sobre la base real**:
   - Lista los módulos de negocio que se crearán con `uv run python tools/nuevo_modulo.py <nombre>`.
   - Identifica explícitamente qué carga pesada o escalable va en `crates/core/` desde el día 0.
   - Si hacen falta servicios OCI (ej. base de datos, caché), agrégalos a `compose.yaml` y
     `compose.dev.yaml` con `healthcheck` real y `depends_on: condition: service_healthy`.
   - Declara nuevas variables de entorno en `.env.example` y valídalas en `kernel/settings.py`.
3. **Conectar y verificar**:
   - Ejecuta `uv sync` para compilar `crates/native` con `maturin`.
   - Ejecuta `./tools/verify.sh` (y `./tools/verify.sh --oci` si añadiste servicios o cambiaste Docker).

## Qué NO hacer
- No generes carpetas llenas de documentos teóricos (`SPEC`, `THREAT_MODEL`, etc.) si el usuario no los pide.
- No agregues frameworks pesados por defecto hasta confirmar que realmente se necesitan.
