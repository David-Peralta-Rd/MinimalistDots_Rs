"""Frontera única autorizada para conectar Python con el núcleo Rust (`_native`)."""

from __future__ import annotations

from dataclasses import dataclass

from __PROJECT_SLUG__.kernel.errors import NativeBridgeError

try:
    from __PROJECT_SLUG__ import _native
except ImportError as exc:  # pragma: no cover - falla explícita si falta compilar
    _IMPORT_ERROR: ImportError | None = exc
    _native_mod = None
else:
    _IMPORT_ERROR = None
    _native_mod = _native


@dataclass(frozen=True)
class BatchResult:
    """Resultado tipado del procesamiento de lote en Rust."""

    count: int
    total: float
    mean: float
    min_value: float
    max_value: float


def native_version() -> str:
    """Devuelve la versión compilada de `crates/core`."""
    if _native_mod is None:
        raise NativeBridgeError(
            "Extensión Rust `_native` no disponible. Ejecuta `uv sync` para compilarla."
        ) from _IMPORT_ERROR
    return str(_native_mod.native_version())


def process_batch(values: list[float]) -> BatchResult:
    """Delega el cómputo de lote al núcleo Rust (`crates/core`)."""
    if _native_mod is None:
        raise NativeBridgeError(
            "Extensión Rust `_native` no disponible. Ejecuta `uv sync` para compilarla."
        ) from _IMPORT_ERROR
    try:
        raw = _native_mod.process_batch(values)
    except ValueError as exc:
        raise NativeBridgeError(str(exc)) from exc
    return BatchResult(
        count=int(raw.count),
        total=float(raw.total),
        mean=float(raw.mean),
        min_value=float(raw.min),
        max_value=float(raw.max),
    )
