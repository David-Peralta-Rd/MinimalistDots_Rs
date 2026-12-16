---
name: verify-connections
description: >-
  Verifica rutas del kernel, configuración, fronteras de módulos, puente Python↔Rust
  (PyO3/maturin) y contenedores OCI (Docker/Podman). Usar tras cambios en kernel,
  conexiones, dependencias o archivos Docker/compose.
---

# Verificar Conexiones y Contenedores

Ejecuta la verificación integral del proyecto sin depender de comandos deprecados.

## Pasos

1. Verifica primero en local (Python + Rust + fronteras + Compose config):
   ```bash
   ./tools/verify.sh
   ```
2. Si se modificaron `Dockerfile`, `Dockerfile.dev`, `compose.yaml`, `compose.dev.yaml`,
   dependencias o el arranque de servicios, ejecuta también la prueba de construcción y
   healthcheck dentro del contenedor OCI:
   ```bash
   ./tools/verify.sh --oci
   ```
3. Si falla un paso:
   - **ruff / mypy**: revisa tipado estricto y `_native.pyi` si agregaste símbolos en Rust.
   - **lint-imports / test_architecture**: verifica que ningún módulo importe internos de otro
     ni importe `_native` fuera de `kernel/native.py`.
   - **cargo clippy / test**: mantén la lógica de negocio pesada en `crates/core/` y sin `unwrap`/`panic`.
   - **OCI compose**: usa `compose.yaml` sin atributo `version:` obsoleto y comprueba que `--health`
     devuelva exit code `0`.

## Regla de cierre
No reportes la tarea como verificada hasta que `./tools/verify.sh` salga con código `0`.
