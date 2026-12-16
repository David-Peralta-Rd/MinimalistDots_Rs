"""Configuración 12-factor validada al arrancar (único lugar que lee os.environ)."""

from __future__ import annotations

import os
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path

from __PROJECT_SLUG__.kernel.errors import ConfigError
from __PROJECT_SLUG__.kernel.paths import ProjectPaths

VALID_ENVS = frozenset({"dev", "staging", "prod"})
VALID_LOG_LEVELS = frozenset({"DEBUG", "INFO", "WARNING", "ERROR"})


def _parse_dotenv(path: Path) -> dict[str, str]:
    if not path.is_file():
        return {}
    parsed: dict[str, str] = {}
    for raw_line in path.read_text(encoding="utf-8").splitlines():
        line = raw_line.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        key, value = line.split("=", 1)
        key = key.strip()
        value = value.strip()
        if len(value) >= 2 and value[0] == value[-1] and value[0] in {"'", '"'}:
            value = value[1:-1]
        if key:
            parsed[key] = value
    return parsed


@dataclass(frozen=True)
class AppSettings:
    """Parámetros validados de ejecución para __PROJECT__."""

    app_name: str
    app_env: str
    log_level: str
    host: str
    port: int


def load_settings(
    paths: ProjectPaths | None = None,
    environ: Mapping[str, str] | None = None,
) -> AppSettings:
    """Carga y valida la configuración desde `environ` y `.env`."""
    resolved_paths = paths or ProjectPaths.discover()
    dotenv_values = _parse_dotenv(resolved_paths.env_file)
    source = os.environ if environ is None else environ

    def get(key: str, default: str) -> str:
        val = source.get(key)
        if val is not None:
            return val.strip()
        return dotenv_values.get(key, default).strip()

    app_name = get("APP_NAME", "__PROJECT__")
    if not app_name:
        raise ConfigError("APP_NAME no puede estar vacío")

    app_env = get("APP_ENV", "dev").lower()
    if app_env not in VALID_ENVS:
        raise ConfigError(f"APP_ENV inválido: {app_env!r} (esperado: {sorted(VALID_ENVS)})")

    log_level = get("LOG_LEVEL", "INFO").upper()
    if log_level not in VALID_LOG_LEVELS:
        raise ConfigError(
            f"LOG_LEVEL inválido: {log_level!r} (esperado: {sorted(VALID_LOG_LEVELS)})"
        )

    host = get("APP_HOST", "127.0.0.1")
    if not host:
        raise ConfigError("APP_HOST no puede estar vacío")

    raw_port = get("APP_PORT", "8000")
    try:
        port = int(raw_port)
    except ValueError as exc:
        raise ConfigError(f"APP_PORT debe ser entero: {raw_port!r}") from exc
    if not (1 <= port <= 65535):
        raise ConfigError(f"APP_PORT fuera de rango (1..65535): {port}")

    return AppSettings(
        app_name=app_name,
        app_env=app_env,
        log_level=log_level,
        host=host,
        port=port,
    )
