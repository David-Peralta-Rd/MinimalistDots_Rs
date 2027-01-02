"""Paso: compilación e instalación del binario `md` (Rust)."""

import os
import shutil
import socket
import subprocess
import time
from pathlib import Path

from installer.context import Context

ORDER = 49


def _ui_socket_path() -> Path:
    runtime = os.environ.get("XDG_RUNTIME_DIR", "")
    if runtime:
        return Path(runtime) / "md-ui.sock"
    user = os.environ.get("USER", "user")
    return Path(f"/tmp/md-ui-{user}.sock")  # noqa: S108


def _send_daemon_cmd(sock_path: Path, cmd: str) -> bool:
    try:
        with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as client:
            client.settimeout(0.3)
            client.connect(str(sock_path))
            client.sendall(f"{cmd}\n".encode())
            client.recv(64)
        return True
    except OSError:
        return False


def restart_ui_daemon(dest: Path) -> bool:
    """Detiene el demonio GPUI antiguo si está vivo y lo relanza con el nuevo binario."""
    sock = _ui_socket_path()
    if not _send_daemon_cmd(sock, "quit"):
        return False

    for _ in range(20):
        if not sock.exists():
            break
        time.sleep(0.05)
    time.sleep(0.2)

    if os.environ.get("WAYLAND_DISPLAY") and dest.is_file():
        subprocess.Popen(  # noqa: S603
            [str(dest), "launcher", "--daemon"],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            start_new_session=True,
        )

    print("  demonio GPUI reiniciado con el nuevo binario")
    return True


def run(ctx: Context) -> None:
    repo = ctx.paths.repo
    if not (repo / "Cargo.toml").is_file():
        print("  sin código Rust en el repo; se omite.")
        return

    cargo_bin = shutil.which("cargo")
    if cargo_bin is None:
        print("  cargo no disponible; instala Rust (rustup) y compila manualmente.")
        return

    dest = ctx.paths.home / ".local" / "bin" / "md"
    src = repo / "target" / "release" / "md"

    # Recompila si el binario no existe o el código es más reciente.
    needs_build = not dest.is_file() or not src.is_file()
    if not needs_build:
        try:
            src_mtime = src.stat().st_mtime
            newest = max(
                [p.stat().st_mtime for p in repo.rglob("*.rs") if p.is_file()]
                + [p.stat().st_mtime for p in [repo / "theme" / "palette.toml"] if p.is_file()],
                default=0.0,
            )
            needs_build = newest > src_mtime
        except OSError:
            needs_build = True

    if ctx.dry_run:
        print(f"  + cargo build --release -p md -> {dest}")
        return

    if needs_build:
        print("  compilando `md` (cargo build --release -p md)...")
        subprocess.run(  # noqa: S603
            [cargo_bin, "build", "--release", "-p", "md"],
            cwd=repo,
            check=True,
        )

    if src.is_file():
        dest.parent.mkdir(parents=True, exist_ok=True)
        # Copia a un archivo temporal y renombra: evita "Text file busy" cuando
        # `md` está en ejecución (el proceso conserva el inodo antiguo).
        tmp = dest.with_suffix(".new")
        shutil.copy2(src, tmp)
        os.replace(tmp, dest)
        print(f"  `md` instalado en {dest}")
        restart_ui_daemon(dest)
    else:
        print("  aviso: no se generó el binario `md`.")

    # Asegura los catálogos de idioma para que `md` los encuentre en runtime.
    lang_src = ctx.paths.lang
    lang_dest = ctx.paths.lang_dest
    if lang_src.is_dir() and not ctx.dry_run:
        lang_dest.mkdir(parents=True, exist_ok=True)
        for catalog in lang_src.glob("*.toml"):
            shutil.copy2(catalog, lang_dest / catalog.name)
