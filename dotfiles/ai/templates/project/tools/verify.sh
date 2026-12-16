#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

run_oci_build=false
if [[ "${1:-}" == "--oci" ]]; then
    run_oci_build=true
fi

detect_container_engine() {
    if command -v docker >/dev/null 2>&1; then
        echo "docker"
    elif command -v podman >/dev/null 2>&1; then
        echo "podman"
    else
        echo ""
    fi
}

echo "[1/6] Python lint & strict types (ruff + mypy)"
uv run ruff check .
uv run mypy

echo "[2/6] Fronteras de importación (import-linter)"
uv run lint-imports

echo "[3/6] Rust formato, clippy y tests unitarios"
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace -q

echo "[4/6] Tests de kernel, conexiones Python↔Rust y arquitectura"
uv run pytest

echo "[5/6] Humo de ejecución CLI (--health)"
uv run python -m __PROJECT_SLUG__ --health

echo "[6/6] Validación OCI (compose.yaml y compose.dev.yaml)"
engine="$(detect_container_engine)"
if [[ -z "$engine" ]]; then
    echo "aviso: ni docker ni podman están instalados; se omite validación OCI" >&2
    exit 0
fi

"$engine" compose -f compose.yaml config -q
"$engine" compose -f compose.dev.yaml config -q

if [[ "$run_oci_build" == true ]]; then
    echo "[OCI] Construyendo imagen y probando --health dentro del contenedor ($engine)"
    "$engine" compose -f compose.yaml build
    "$engine" compose -f compose.yaml run --rm --no-deps app --health
fi

echo "OK: verificación completa superada."
