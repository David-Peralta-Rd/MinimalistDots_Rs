import shutil
import socket
import threading
from pathlib import Path

import pytest
from installer.context import Context
from installer.paths import Paths
from installer.steps import ai, lang, network, rust, services, zsh


def _paths(tmp_path: Path) -> Paths:
    return Paths(repo=tmp_path / "repo", home=tmp_path / "home")


def test_update_zshrc_replaces_previous_block() -> None:
    current = (
        "# hola\n"
        "# >>> MinimalistDots zsh >>>\n"
        '[[ -f "$HOME/.zshrc.d/plugins.zsh" ]] && \\\n'
        '    source "$HOME/.zshrc.d/plugins.zsh"\n'
        "# <<< MinimalistDots zsh <<<\n"
        "# adios\n"
    )
    result = zsh.update_zshrc(current, zsh.ZSHRC_BLOCK)
    assert "# hola" in result and "# adios" in result
    assert result.count(zsh.ZSHRC_MARKER_START) == 1
    assert result.strip().endswith(zsh.ZSHRC_MARKER_END)


def test_aliases_point_to_md() -> None:
    assert 'alias ai-up="$HOME/.local/bin/md ai up"' in zsh.ALIASES
    assert 'alias ai-config="$HOME/.local/bin/md ai config"' in zsh.ALIASES


def test_plugins_zsh_sources_detected_paths() -> None:
    content = zsh._plugins_zsh("/a/autocomplete.zsh", "/b/autosuggestions.zsh", "/c/syntax.zsh")
    assert 'source "/a/autocomplete.zsh"' in content
    assert 'source "/b/autosuggestions.zsh"' in content
    assert 'source "/c/syntax.zsh"' in content


def test_set_parallel_downloads_updates_existing() -> None:
    assert network.set_parallel_downloads("[options]\nParallelDownloads = 5\n", 10) == (
        "[options]\nParallelDownloads = 10\n"
    )


def test_set_parallel_downloads_uncomments() -> None:
    assert network.set_parallel_downloads("[options]\n#ParallelDownloads = 5\n", 10) == (
        "[options]\nParallelDownloads = 10\n"
    )


def test_set_parallel_downloads_inserts_when_missing() -> None:
    result = network.set_parallel_downloads("[options]\nHoldPkg = pacman\n", 10)
    assert result.startswith("[options]\nParallelDownloads = 10\n")


def test_services_deploys_and_removes_old(tmp_path: Path) -> None:
    paths = _paths(tmp_path)
    (paths.hypr_services).mkdir(parents=True)
    (paths.hypr_services / "polkit.lua").write_text("-- polkit\n")
    (paths.hypr_services / "wallpaper.lua").write_text("-- wallpaper\n")

    # Un servicio antiguo que debe borrarse.
    paths.services.mkdir(parents=True)
    (paths.services / "old.lua").write_text("-- old\n")

    services.run(Context(paths=paths, dry_run=False, language="es"))

    assert (paths.services / "polkit.lua").exists()
    assert (paths.services / "wallpaper.lua").exists()
    assert not (paths.services / "old.lua").exists()


def test_lang_deploys_catalogs(tmp_path: Path) -> None:
    paths = _paths(tmp_path)
    paths.lang.mkdir(parents=True)
    (paths.lang / "es.toml").write_text(
        '[meta]\ncodigo = "es"\nnombre = "Español"\n'
    )
    (paths.lang / "en.toml").write_text(
        '[meta]\ncodigo = "en"\nnombre = "English"\n'
    )

    lang.run(Context(paths=paths, dry_run=False, language="es"))

    assert (paths.lang_dest / "es.toml").exists()
    assert (paths.lang_dest / "en.toml").exists()


def test_ai_copies_templates_and_configs(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    paths = _paths(tmp_path)
    (paths.ai_src / "templates" / "project" / ".agents" / "rules").mkdir(parents=True)
    (paths.ai_src / "templates" / "project" / ".agents" / "skills" / "idea").mkdir(parents=True)
    (paths.ai_src / "templates" / "project" / "AGENTS.md").write_text("# agents\n")
    (paths.ai_src / "templates" / "project" / ".agents" / "rules" / "ui-design.md").write_text(
        "# ui\n"
    )
    (
        paths.ai_src / "templates" / "project" / ".agents" / "skills" / "idea" / "SKILL.md"
    ).write_text("# idea\n")
    (paths.ai_src / "config").mkdir(parents=True)
    (paths.ai_src / "config" / "models.env.example").write_text("# models\n")

    ctx = Context(paths=paths, dry_run=False, language="es")
    monkeypatch.setattr(shutil, "which", lambda _name: "/usr/bin/antigravity")
    monkeypatch.setattr(Context, "run_ok", lambda _self, *_a, **_k: True)

    ai.run(ctx)

    assert (paths.ai_dir / "templates" / "project" / "AGENTS.md").exists()
    assert (paths.ai_dir / "templates" / "project" / ".agents" / "rules" / "ui-design.md").exists()
    assert (
        paths.ai_dir / "templates" / "project" / ".agents" / "skills" / "idea" / "SKILL.md"
    ).exists()
    assert (paths.ai_conf / "models.env").exists()
    assert (paths.home / ".gemini" / "config").is_dir()
    assert (paths.home / ".gemini" / "config" / "rules" / "ui-design.md").exists()
    assert (paths.home / ".gemini" / "config" / "skills" / "idea" / "SKILL.md").exists()


def test_restart_ui_daemon_sends_quit_when_socket_active(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("XDG_RUNTIME_DIR", str(tmp_path))
    monkeypatch.delenv("WAYLAND_DISPLAY", raising=False)

    assert not rust.restart_ui_daemon(tmp_path / "md")

    sock_path = tmp_path / "md-ui.sock"
    received: list[str] = []

    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as server:
        server.bind(str(sock_path))
        server.listen(1)

        def serve_once() -> None:
            conn, _ = server.accept()
            with conn:
                data = conn.recv(64).decode().strip()
                received.append(data)
                conn.sendall(b"ok\n")
            sock_path.unlink(missing_ok=True)

        worker = threading.Thread(target=serve_once)
        worker.start()
        try:
            assert rust.restart_ui_daemon(tmp_path / "md")
        finally:
            worker.join(timeout=2.0)

    assert received == ["quit"]
