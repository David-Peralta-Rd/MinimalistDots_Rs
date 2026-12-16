---
name: new-module
description: >-
  Crea un nuevo módulo de negocio aislado bajo src/__PROJECT_SLUG__/modules/
  con su interfaz public.py, pruebas iniciales y opcionalmente su conexión al núcleo Rust.
  Usar cuando el usuario pida añadir una nueva funcionalidad o dominio.
---

# Crear Nuevo Módulo

## Pasos

1. Genera el módulo con el script oficial (nunca a mano):
   ```bash
   uv run python tools/nuevo_modulo.py <nombre_snake_case>
   ```
2. Implementa la lógica de orquestación dentro del nuevo módulo y expón únicamente
   las funciones o tipos públicos en `src/__PROJECT_SLUG__/modules/<nombre>/public.py`.
3. Si el módulo incluye algún proceso de carga, cálculo intensivo o potencial cuello
   de botella, colócalo en `crates/core/src/`, expónelo en `crates/native/src/lib.rs`,
   actualiza `src/__PROJECT_SLUG__/_native.pyi` y envuélvelo en `kernel/native.py`.
4. Ejecuta la verificación completa:
   ```bash
   ./tools/verify.sh
   ```

## Restricciones
- No crees carpetas `utils/`, `helpers/`, `common/` ni `shared/`.
- No importes archivos internos de otros módulos; comunícate únicamente vía su `public.py`.
- Lee variables de entorno solo en `kernel/settings.py` y rutas solo desde `kernel/paths.py`.
