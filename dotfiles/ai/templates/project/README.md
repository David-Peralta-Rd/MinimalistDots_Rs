# __PROJECT__

Base modular **Python + Rust (PyO3)** con kernel de rutas centralizado, verificación de conexiones y soporte OCI estándar (`docker` / `podman`).

## Estructura

```text
├── AGENTS.md                        # Reglas del proyecto para Antigravity y Antigravity IDE
├── .agents/rules/                   # Reglas modulares de Antigravity (p. ej. diseño UI)
├── .agents/skills/                  # Skills nativas de Antigravity
├── crates/
│   ├── core/                        # Rust puro (#![forbid(unsafe_code)]) para carga pesada
│   └── native/                      # Puente PyO3 -> __PROJECT_SLUG__._native
├── src/__PROJECT_SLUG__/
│   ├── kernel/                      # paths.py, settings.py, errors.py, native.py
│   └── modules/                     # Módulos aislados con interfaz pública en public.py
├── tools/
│   ├── verify.sh                    # Verificación completa (Python + Rust + OCI)
│   └── nuevo_modulo.py              # Generador de módulos
├── tests/                           # Humo de kernel, conexiones Python<->Rust y arquitectura
├── Dockerfile / Dockerfile.dev
└── compose.yaml / compose.dev.yaml
```

## Arranque rápido

```bash
cp .env.example .env
uv sync
./tools/verify.sh
```

## Probar la conexión Python ↔ Rust y salud del sistema

```bash
uv run python -m __PROJECT_SLUG__ --health
```

## Contenedores OCI (Docker o Podman)

```bash
docker compose up --build -d
docker compose ps
```

Para desarrollo con recarga de `src/`:

```bash
docker compose -f compose.dev.yaml up --build
```

## Nuevo módulo

```bash
uv run python tools/nuevo_modulo.py <nombre>
```
