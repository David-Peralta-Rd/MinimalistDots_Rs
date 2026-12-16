"""Interfaz pública del módulo `system`: verifica kernel, rutas y puente Rust."""

from __future__ import annotations

from dataclasses import asdict, dataclass

from __PROJECT_SLUG__.kernel.native import native_version, process_batch
from __PROJECT_SLUG__.kernel.paths import ProjectPaths
from __PROJECT_SLUG__.kernel.settings import AppSettings, load_settings


@dataclass(frozen=True)
class SystemHealth:
    """Estado de conexiones internas del sistema."""

    status: str
    app_name: str
    app_env: str
    root: str
    rust_core_version: str
    sample_mean: float

    def to_dict(self) -> dict[str, object]:
        return asdict(self)


def health_report(
    paths: ProjectPaths | None = None,
    settings: AppSettings | None = None,
) -> SystemHealth:
    """Verifica rutas, settings y ejecución real Python ↔ Rust."""
    resolved_paths = paths or ProjectPaths.discover()
    resolved_settings = settings or load_settings(resolved_paths)
    batch = process_batch([10.0, 20.0, 30.0])

    return SystemHealth(
        status="ok",
        app_name=resolved_settings.app_name,
        app_env=resolved_settings.app_env,
        root=str(resolved_paths.root),
        rust_core_version=native_version(),
        sample_mean=batch.mean,
    )
