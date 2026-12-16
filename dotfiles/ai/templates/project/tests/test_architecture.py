from __future__ import annotations

import ast
from pathlib import Path

from __PROJECT_SLUG__.kernel.paths import ProjectPaths

FORBIDDEN_DIR_NAMES = frozenset({"utils", "helpers", "common", "shared"})


def test_no_forbidden_catchall_directories() -> None:
    paths = ProjectPaths.discover()
    found = [
        p
        for p in paths.package.rglob("*")
        if p.is_dir() and p.name in FORBIDDEN_DIR_NAMES
    ]
    assert not found, f"Carpetas prohibidas detectadas: {found}"


def test_every_business_module_exposes_public_interface() -> None:
    paths = ProjectPaths.discover()
    modules_dir = paths.package / "modules"
    assert modules_dir.is_dir()
    for entry in modules_dir.iterdir():
        if entry.is_dir() and not entry.name.startswith("__"):
            assert (entry / "public.py").is_file(), (
                f"El módulo {entry.name} debe exponer public.py"
            )


def test_only_kernel_native_imports_rust_extension() -> None:
    paths = ProjectPaths.discover()
    allowed = (paths.package / "kernel" / "native.py").resolve()
    violations: list[Path] = []

    for py_file in paths.package.rglob("*.py"):
        if py_file.resolve() == allowed:
            continue
        tree = ast.parse(py_file.read_text(encoding="utf-8"), filename=str(py_file))
        for node in ast.walk(tree):
            if isinstance(node, ast.ImportFrom):
                if node.module and "_native" in node.module:
                    violations.append(py_file)
                elif any(alias.name == "_native" for alias in node.names):
                    violations.append(py_file)
            elif isinstance(node, ast.Import):
                if any("_native" in alias.name for alias in node.names):
                    violations.append(py_file)

    assert not violations, f"Solo kernel/native.py puede importar _native: {violations}"
