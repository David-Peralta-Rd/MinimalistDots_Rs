#!/usr/bin/env python3
"""Crea un nuevo módulo de negocio aislado bajo `src/__PROJECT_SLUG__/modules/`."""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MODULES_DIR = ROOT / "src" / "__PROJECT_SLUG__" / "modules"
TESTS_DIR = ROOT / "tests"


def slugify(raw: str) -> str:
    slug = raw.strip().lower().replace("-", "_").replace(" ", "_")
    if not re.fullmatch(r"[a-z][a-z0-9_]*", slug):
        raise ValueError(f"nombre de módulo inválido: {raw!r} (usa snake_case alfanumérico)")
    if slug in {"utils", "helpers", "common", "shared"}:
        raise ValueError(f"nombre reservado/prohibido: {slug!r}; nombra por concepto de negocio")
    return slug


def create_module(name: str) -> Path:
    module_dir = MODULES_DIR / name
    if module_dir.exists():
        raise FileExistsError(f"el módulo ya existe: {module_dir}")

    module_dir.mkdir(parents=True, exist_ok=False)

    (module_dir / "__init__.py").write_text(
        f'"""Módulo `{name}` (acceso público vía `public.py`)."""\n\n'
        f"from __PROJECT_SLUG__.modules.{name}.public import status\n\n"
        '__all__ = ["status"]\n',
        encoding="utf-8",
    )

    (module_dir / "public.py").write_text(
        f'"""Interfaz pública del módulo `{name}`."""\n\n'
        "from __future__ import annotations\n\n"
        "from __PROJECT_SLUG__.kernel.paths import ProjectPaths\n\n\n"
        "def status(paths: ProjectPaths | None = None) -> dict[str, str]:\n"
        '    """Punto de entrada público de ejemplo conectado al kernel."""\n'
        "    resolved = paths or ProjectPaths.discover()\n"
        f'    return {{"module": "{name}", "root": str(resolved.root)}}\n',
        encoding="utf-8",
    )

    TESTS_DIR.mkdir(parents=True, exist_ok=True)
    test_file = TESTS_DIR / f"test_module_{name}.py"
    if not test_file.exists():
        test_file.write_text(
            f"from __PROJECT_SLUG__.modules.{name}.public import status\n\n\n"
            f"def test_{name}_status() -> None:\n"
            "    info = status()\n"
            f'    assert info["module"] == "{name}"\n',
            encoding="utf-8",
        )

    return module_dir


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Crea un módulo aislado en modules/")
    parser.add_argument("name", help="Nombre del módulo en snake_case (concepto de negocio)")
    args = parser.parse_args(argv)

    try:
        slug = slugify(args.name)
        module_dir = create_module(slug)
    except (ValueError, FileExistsError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1

    print(f"módulo creado: {module_dir}")
    print("siguiente: ejecuta ./tools/verify.sh para validar fronteras, tipos y tests")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
