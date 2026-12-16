"""Punto de entrada CLI mínimo de __PROJECT__."""

from __future__ import annotations

import argparse
import json
import sys

from __PROJECT_SLUG__.kernel.errors import AppError
from __PROJECT_SLUG__.modules.system.public import health_report


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="__PROJECT_CRATE__")
    parser.add_argument(
        "--health",
        action="store_true",
        help="Verifica kernel, settings y puente Python↔Rust e imprime JSON.",
    )
    args = parser.parse_args(argv)

    try:
        report = health_report()
    except AppError as exc:
        print(json.dumps({"status": "error", "detail": str(exc)}), file=sys.stderr)
        return 1

    if args.health:
        print(json.dumps(report.to_dict(), ensure_ascii=False))
        return 0

    print(
        f"{report.app_name} [{report.app_env}] listo "
        f"(rust-core={report.rust_core_version}, root={report.root})"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
