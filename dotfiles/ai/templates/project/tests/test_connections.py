from __future__ import annotations

import json

import pytest

from __PROJECT_SLUG__.__main__ import main
from __PROJECT_SLUG__.kernel.errors import NativeBridgeError
from __PROJECT_SLUG__.kernel.native import native_version, process_batch
from __PROJECT_SLUG__.modules.system.public import health_report


def test_rust_native_bridge_processes_batch() -> None:
    assert native_version() == "0.1.0"
    result = process_batch([2.0, 4.0, 6.0])
    assert result.count == 3
    assert result.total == 12.0
    assert result.mean == 4.0
    assert result.min_value == 2.0
    assert result.max_value == 6.0


def test_rust_native_bridge_rejects_empty_batch() -> None:
    with pytest.raises(NativeBridgeError):
        process_batch([])


def test_system_health_report_connects_kernel_and_rust() -> None:
    report = health_report()
    assert report.status == "ok"
    assert report.rust_core_version == "0.1.0"
    assert report.sample_mean == 20.0


def test_cli_health_flag_outputs_valid_json(capsys: pytest.CaptureFixture[str]) -> None:
    code = main(["--health"])
    assert code == 0
    payload = json.loads(capsys.readouterr().out)
    assert payload["status"] == "ok"
    assert payload["rust_core_version"] == "0.1.0"
