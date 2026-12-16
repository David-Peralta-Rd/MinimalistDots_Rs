from __future__ import annotations

from pathlib import Path

import pytest

from __PROJECT_SLUG__.kernel.errors import ConfigError
from __PROJECT_SLUG__.kernel.paths import ProjectPaths
from __PROJECT_SLUG__.kernel.settings import load_settings


def test_project_paths_discovers_repo_root() -> None:
    paths = ProjectPaths.discover()
    assert paths.root.is_absolute()
    assert (paths.root / "pyproject.toml").is_file()
    assert paths.src.is_dir()
    assert paths.crates.is_dir()
    assert paths.package.is_dir()


def test_project_paths_respects_app_root(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("APP_ROOT", str(tmp_path))
    paths = ProjectPaths.discover()
    assert paths.root == tmp_path.resolve()
    assert paths.data == (tmp_path / "var" / "data").resolve()


def test_load_settings_reads_dotenv_and_validates(tmp_path: Path) -> None:
    (tmp_path / ".env").write_text(
        'APP_NAME="demo-app"\nAPP_ENV=prod\nLOG_LEVEL=debug\nAPP_PORT=9090\n',
        encoding="utf-8",
    )
    paths = ProjectPaths.discover(root=tmp_path)
    settings = load_settings(paths=paths, environ={})
    assert settings.app_name == "demo-app"
    assert settings.app_env == "prod"
    assert settings.log_level == "DEBUG"
    assert settings.port == 9090


def test_load_settings_rejects_invalid_port(tmp_path: Path) -> None:
    paths = ProjectPaths.discover(root=tmp_path)
    with pytest.raises(ConfigError):
        load_settings(paths=paths, environ={"APP_PORT": "99999"})
