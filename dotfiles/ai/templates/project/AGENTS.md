# AGENTS.md — __PROJECT__

Entorno de trabajo optimizado para **Google Antigravity** (`antigravity` y `antigravity-ide`).

## Stack y fronteras
- **Python (`src/__PROJECT_SLUG__/`)**: orquestación, administración, entrada/salida y módulos de negocio.
- **Rust (`crates/core/` + `crates/native/`)**: todo proceso de carga pesada, cómputo intensivo o potencial cuello de botella.
  - `crates/core/`: lógica pura (`#![forbid(unsafe_code)]`, sin PyO3), probada con `cargo test`.
  - `crates/native/`: puente PyO3 (`0.30`) delgado que expone `__PROJECT_SLUG__._native`.
- **Contenedores OCI (`Dockerfile`, `compose.yaml`)**: compatible con Docker y Podman (sin atributos deprecados).

## Kernel separado del sistema (`src/__PROJECT_SLUG__/kernel/`)
- `kernel/paths.py`: única fuente de verdad de rutas (`ProjectPaths` inmutable). Nunca compongas rutas a mano con strings ni uses `sys.path` o `PYTHONPATH`.
- `kernel/settings.py`: única fuente autorizada para leer variables de entorno (`.env` / `os.environ`) y validar configuración al arrancar.
- `kernel/errors.py`: excepciones base tipadas del sistema.
- `kernel/native.py`: única frontera autorizada para importar `__PROJECT_SLUG__._native`.

## Módulos de negocio (`src/__PROJECT_SLUG__/modules/`)
- Cada módulo vive en `src/__PROJECT_SLUG__/modules/<nombre>/` y expone su API únicamente en `public.py`.
- Prohibido importar archivos internos de otro módulo o crear carpetas `utils/`, `helpers/` o `common/`.
- Las fronteras se validan automáticamente con `import-linter` y `tests/test_architecture.py`.
- Para crear un módulo nuevo: `uv run python tools/nuevo_modulo.py <nombre>`.

## Verificación (una sola pasada)
Antes de dar por terminada cualquier tarea, ejecuta:
```bash
./tools/verify.sh
```
Incluye: `ruff`, `mypy --strict`, `lint-imports`, `cargo fmt/clippy/test`, `pytest` (humo de kernel, rutas, conexiones Python↔Rust y arquitectura) y validación de `compose.yaml`.
Para construir y validar también el contenedor OCI + healthcheck real:
```bash
./tools/verify.sh --oci
```

## Flujo en Antigravity
- Usa `/plan` antes de cambios multi-archivo o de arquitectura.
- Usa `/grill-me` cuando falte alinear requisitos o contratos de conexión.
- Skills del proyecto en `.agents/skills/`: `idea`, `project-bootstrap`, `verify-connections`, `new-module`.
- Reglas de diseño UI en `.agents/rules/ui-design.md`: aplicar siempre buenas prácticas responsive y bordes concéntricos matemáticos ($R_{\text{int}} = \max(0, R_{\text{ext}} - P - B)$) con contenedor/borde flotante interior en cualquier interfaz.
- No hagas commit automático salvo petición explícita del usuario.
