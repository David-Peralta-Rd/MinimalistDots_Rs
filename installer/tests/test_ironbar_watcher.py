import importlib.util
from pathlib import Path

MODULE_PATH = (
    Path(__file__).resolve().parents[2]
    / "dotfiles"
    / "config"
    / "ironbar"
    / "ws_watcher.py"
)


def _load_watcher():
    spec = importlib.util.spec_from_file_location("ws_watcher", MODULE_PATH)
    assert spec is not None and spec.loader is not None
    mod = importlib.util.module_from_spec(spec)
    import sys
    sys.modules["ws_watcher"] = mod
    spec.loader.exec_module(mod)
    return mod


def test_filters_only_active_workspace_visible_clients(tmp_path: Path) -> None:
    watcher = _load_watcher()
    resolver = watcher.DesktopIconResolver(search_dirs=[tmp_path])

    active_ws = {"id": 1, "name": "1", "lastwindow": "0x20"}
    clients = [
        {
            "address": "0x30",
            "class": "antigravity-app",
            "title": "App",
            "workspace": {"id": 1},
            "mapped": True,
            "hidden": False,
        },
        {
            "address": "0x10",
            "class": "brave-browser",
            "title": "Browser WS2",
            "workspace": {"id": 2},
            "mapped": True,
            "hidden": False,
        },
        {
            "address": "0x20",
            "class": "programing-terminal",
            "title": "Term",
            "workspace": {"id": 1},
            "mapped": True,
            "hidden": False,
        },
        {
            "address": "0x40",
            "class": "foot",
            "title": "Hidden",
            "workspace": {"id": 1},
            "mapped": True,
            "hidden": True,
        },
        {
            "address": "0x50",
            "class": "foot",
            "title": "Unmapped",
            "workspace": {"id": 1},
            "mapped": False,
            "hidden": False,
        },
    ]

    ws_label, items = watcher.build_workspace_snapshot(active_ws, clients, resolver)
    assert ws_label == "1"
    assert [i.address for i in items] == ["0x20", "0x30"]
    assert items[0].icon == "icon:foot"
    assert items[0].focused is True
    assert items[1].icon == "icon:antigravity"
    assert items[1].focused is False


def test_icon_resolver_uses_overrides_desktop_and_fallback(tmp_path: Path) -> None:
    watcher = _load_watcher()
    desktop = tmp_path / "org.example.Editor.desktop"
    desktop.write_text(
        "[Desktop Entry]\nName=Example Editor\nStartupWMClass=example-edit\nIcon=text-editor\n",
        encoding="utf-8",
    )
    resolver = watcher.DesktopIconResolver(search_dirs=[tmp_path])

    assert resolver.resolve("programing-terminal") == "icon:foot"
    assert resolver.resolve("antigravity-app") == "icon:antigravity"
    assert resolver.resolve("brave-browser") == "icon:brave-desktop"
    assert resolver.resolve("example-edit") == "icon:text-editor"
    assert resolver.resolve("unknown-random-app") == watcher.DEFAULT_ICON


def test_caps_slots_and_handles_empty_workspace(tmp_path: Path) -> None:
    watcher = _load_watcher()
    resolver = watcher.DesktopIconResolver(search_dirs=[tmp_path])

    ws_label, empty_items = watcher.build_workspace_snapshot({"id": 3, "name": "3"}, [], resolver)
    assert ws_label == "3"
    assert empty_items == []
    vars_empty = watcher.build_ironvars(ws_label, empty_items, max_slots=4)
    assert vars_empty["ws_id"] == "3"
    assert vars_empty["ws_empty"] == "true"
    assert vars_empty["ws_has_apps"] == "false"
    assert vars_empty["ws_app_0_show"] == "false"

    sample_item = watcher.SlotItem("0x01", "foot", "Term", "icon:foot", True)
    vars_nonempty = watcher.build_ironvars("1", [sample_item], max_slots=4)
    assert vars_nonempty["ws_empty"] == "false"
    assert vars_nonempty["ws_has_apps"] == "true"
    assert vars_nonempty["ws_app_0_show"] == "true"

    many_clients = [
        {"address": f"0x{i:02x}", "class": "foot", "title": f"t{i}", "workspace": {"id": 1}}
        for i in range(15)
    ]
    _, capped = watcher.build_workspace_snapshot({"id": 1, "name": "1"}, many_clients, resolver, max_slots=12)
    assert len(capped) == 12


def test_layout_metrics_concentric_across_resolutions() -> None:
    watcher = _load_watcher()
    cfg = dict(watcher.DEFAULT_LAYOUT)

    prev_item = 0
    for mon_h in (768.0, 1080.0, 1440.0, 2160.0):
        m = watcher.compute_layout_metrics(mon_h, cfg)
        assert m["radius_inner"] == max(0, m["radius_outer"] - m["frame_pad"] - m["frame_border"])
        assert m["radius_item"] == max(0, m["radius_inner"] - m["inner_pad"] - m["inner_border"])
        assert m["radius_icon"] == max(0, m["radius_item"] - m["icon_pad"] - m["item_border"])
        assert m["icon_size"] <= m["item_size"] - 2 * m["icon_pad"]
        assert m["item_size"] >= prev_item
        prev_item = m["item_size"]

    m_1080 = watcher.compute_layout_metrics(1080.0, cfg)
    m_scaled = watcher.compute_layout_metrics(1080.0, {**cfg, "factor": 1.25})
    assert m_scaled["item_size"] > m_1080["item_size"]
    assert m_scaled["icon_size"] > m_1080["icon_size"]

    css = watcher.render_metrics_css(m_1080, monitor_h=1080.0, factor=1.0)
    assert f"--radius-outer: {m_1080['radius_outer']}px;" in css
    assert f"--radius-inner: {m_1080['radius_inner']}px;" in css
    assert f"--radius-icon: {m_1080['radius_icon']}px;" in css
    assert f"--icon-size: {m_1080['icon_size']}px;" in css
