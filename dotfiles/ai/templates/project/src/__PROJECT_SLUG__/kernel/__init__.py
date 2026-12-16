"""Kernel transversal de __PROJECT__: rutas, configuración, errores y puente Rust."""

from __PROJECT_SLUG__.kernel.errors import AppError, ConfigError, NativeBridgeError
from __PROJECT_SLUG__.kernel.paths import ProjectPaths
from __PROJECT_SLUG__.kernel.settings import AppSettings, load_settings

__all__ = [
    "AppError",
    "AppSettings",
    "ConfigError",
    "NativeBridgeError",
    "ProjectPaths",
    "load_settings",
]
