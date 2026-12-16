"""Fuente única e inmutable de todas las rutas del proyecto y runtime."""

from __future__ import annotations

import os
from dataclasses import dataclass
from pathlib import Path


def _detect_root() -> Path:
    env_root = os.environ.get("APP_ROOT", "").strip()
    if env_root:
        return Path(env_root).expanduser().resolve()

    repo_candidate = Path(__file__).resolve().parents[3]
    if (repo_candidate / "pyproject.toml").is_file():
        return repo_candidate

    return Path.cwd().resolve()


@dataclass(frozen=True)
class ProjectPaths:
    """Rutas absolutas e inmutables resueltas desde la raíz del proyecto."""

    root: Path
    package: Path

    @classmethod
    def discover(cls, root: Path | None = None) -> ProjectPaths:
        resolved_root = root.expanduser().resolve() if root is not None else _detect_root()
        package_dir = Path(__file__).resolve().parents[1]
        return cls(root=resolved_root, package=package_dir)

    @property
    def src(self) -> Path:
        return self.root / "src"

    @property
    def crates(self) -> Path:
        return self.root / "crates"

    @property
    def tests(self) -> Path:
        return self.root / "tests"

    @property
    def tools(self) -> Path:
        return self.root / "tools"

    @property
    def config(self) -> Path:
        return self.root / "config"

    @property
    def data(self) -> Path:
        return Path(os.environ.get("APP_DATA_DIR", str(self.root / "var" / "data"))).resolve()

    @property
    def logs(self) -> Path:
        return Path(os.environ.get("APP_LOG_DIR", str(self.root / "var" / "logs"))).resolve()

    @property
    def tmp(self) -> Path:
        return Path(os.environ.get("APP_TMP_DIR", str(self.root / "var" / "tmp"))).resolve()

    @property
    def env_file(self) -> Path:
        return self.root / ".env"

    def ensure_runtime_dirs(self) -> None:
        """Crea los directorios de runtime escribibles cuando se necesiten."""
        for directory in (self.data, self.logs, self.tmp):
            directory.mkdir(parents=True, exist_ok=True)
