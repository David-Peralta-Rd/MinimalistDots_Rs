#!/usr/bin/env python3
"""Watcher de eventos de Hyprland para actualizar los logos por workspace en Ironbar.

Uso:
  ws_watcher.py watch          Escucha socket2 de Hyprland y actualiza ironvars.
  ws_watcher.py sync           Ejecuta una sincronización única.
  ws_watcher.py focus <slot>   Enfoca la ventana asignada al slot indicado.
  ws_watcher.py apply-layout   Recalcula metrics.css y tamaño de iconos desde layout.toml.
"""

from __future__ import annotations

import json
import os
import re
import signal
import socket
import subprocess
import sys
import time
import tomllib
from dataclasses import dataclass
from pathlib import Path
from typing import Any

MAX_SLOTS = 12
DEFAULT_ICON = "icon:application-x-executable"

DEFAULT_LAYOUT: dict[str, float] = {
    "factor": 1.0,
    "margen_inferior_div": 360.0,
    "item_lado_div": 45.0,
    "icono_div": 67.5,
    "fuente_div": 98.0,
    "gap_items_div": 540.0,
    "pad_marco_div": 540.0,
    "pad_interno_div": 270.0,
    "pad_icono_div": 360.0,
    "radio_exterior_div": 67.5,
}

ICON_OVERRIDES: dict[str, str] = {
    "programing-terminal": "foot",
    "antigravity-app": "antigravity",
    "antigravity-ide": "antigravity-ide",
    "brave-browser": "brave-desktop",
}

RELEVANT_EVENTS: frozenset[str] = frozenset(
    {
        "workspace",
        "workspacev2",
        "focusedmon",
        "monitoradded",
        "monitorremoved",
        "openwindow",
        "closewindow",
        "movewindow",
        "movewindowv2",
        "activewindow",
        "activewindowv2",
        "windowtitlev2",
    }
)


def _runtime_dir() -> Path:
    return Path(os.environ.get("XDG_RUNTIME_DIR") or "/tmp")


def state_file_path() -> Path:
    return _runtime_dir() / "md-ironbar-slots.json"


def pid_file_path() -> Path:
    return _runtime_dir() / "md-ironbar-watcher.pid"


def config_dir_path() -> Path:
    return Path(__file__).resolve().parent


def load_layout_config(path: Path) -> dict[str, float]:
    cfg = dict(DEFAULT_LAYOUT)
    if not path.is_file():
        return cfg
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError):
        return cfg
    section = data.get("escala") if isinstance(data, dict) else None
    if not isinstance(section, dict):
        return cfg
    for key in DEFAULT_LAYOUT:
        val = section.get(key)
        if isinstance(val, (int, float)) and val > 0:
            cfg[key] = float(val)
    return cfg


def compute_layout_metrics(monitor_h: float, layout_cfg: dict[str, float]) -> dict[str, int]:
    """Calcula medidas concéntricas proporcionales al alto lógico del monitor."""
    factor = max(0.5, min(2.0, float(layout_cfg.get("factor", 1.0))))
    eff_h = max(480.0, float(monitor_h)) * factor

    frame_border = 1
    inner_border = 1
    item_border = 1

    frame_pad = max(2, round(eff_h / layout_cfg["pad_marco_div"]))
    inner_pad = max(2, round(eff_h / layout_cfg["pad_interno_div"]))
    icon_pad = max(1, round(eff_h / layout_cfg["pad_icono_div"]))

    radius_outer = max(10, round(eff_h / layout_cfg["radio_exterior_div"]))
    radius_inner = max(0, radius_outer - frame_pad - frame_border)
    radius_item = max(0, radius_inner - inner_pad - inner_border)
    radius_icon = max(0, radius_item - icon_pad - item_border)

    icon_size = max(12, round(eff_h / layout_cfg["icono_div"]))
    item_size = max(icon_size + 2 * icon_pad, round(eff_h / layout_cfg["item_lado_div"]))
    font_size = max(9, round(eff_h / layout_cfg["fuente_div"]))
    item_gap = max(1, round(eff_h / layout_cfg["gap_items_div"]))
    bottom_gap = max(2, round(eff_h / layout_cfg["margen_inferior_div"]))

    bar_outer_pad = frame_pad + frame_border + 1
    bar_bottom_gap = bottom_gap + frame_pad + frame_border

    return {
        "bar_outer_pad": bar_outer_pad,
        "bar_bottom_gap": bar_bottom_gap,
        "bottom_gap": bottom_gap,
        "radius_outer": radius_outer,
        "frame_pad": frame_pad,
        "frame_border": frame_border,
        "radius_inner": radius_inner,
        "inner_pad": inner_pad,
        "inner_border": inner_border,
        "radius_item": radius_item,
        "icon_pad": icon_pad,
        "item_border": item_border,
        "radius_icon": radius_icon,
        "item_size": item_size,
        "icon_size": icon_size,
        "font_size": font_size,
        "item_gap": item_gap,
    }


def render_metrics_css(
    metrics: dict[str, int],
    *,
    monitor_h: float = 1080.0,
    factor: float = 1.0,
) -> str:
    return f"""/* Autogenerado desde layout.toml según monitor_h = {round(monitor_h)}px (factor = {factor:.2f}).
 * No edites este archivo a mano; edita layout.toml y ejecuta:
 *   python3 ~/.config/ironbar/ws_watcher.py apply-layout
 *
 * Concentricidad matemática:
 *   R_ext ({metrics["radius_outer"]}) -> R_int ({metrics["radius_inner"]}) -> R_item ({metrics["radius_item"]}) -> R_icon ({metrics["radius_icon"]})
 */
:root {{
    --bar-outer-pad: {metrics["bar_outer_pad"]}px;
    --bar-bottom-gap: {metrics["bar_bottom_gap"]}px;

    --radius-outer: {metrics["radius_outer"]}px;
    --frame-pad: {metrics["frame_pad"]}px;
    --frame-border: {metrics["frame_border"]}px;

    --radius-inner: {metrics["radius_inner"]}px;
    --inner-pad: {metrics["inner_pad"]}px;
    --inner-border: {metrics["inner_border"]}px;

    --radius-item: {metrics["radius_item"]}px;
    --icon-pad: {metrics["icon_pad"]}px;
    --item-border: {metrics["item_border"]}px;

    --radius-icon: {metrics["radius_icon"]}px;
    --item-size: {metrics["item_size"]}px;
    --icon-size: {metrics["icon_size"]}px;
    --font-size: {metrics["font_size"]}px;
    --item-gap: {metrics["item_gap"]}px;
}}
"""


def get_active_monitor_height() -> float:
    try:
        monitors = _run_json(["hyprctl", "monitors", "-j"])
    except Exception:
        return 1080.0
    if not isinstance(monitors, list) or not monitors:
        return 1080.0
    target = next((m for m in monitors if m.get("focused")), monitors[0])
    scale = float(target.get("scale") or 1.0)
    if scale <= 0:
        scale = 1.0
    transform = int(target.get("transform") or 0)
    raw_dim = target.get("width") if transform in (1, 3, 5, 7) else target.get("height")
    return float(raw_dim or 1080.0) / scale


def apply_layout(config_dir: Path | None = None, *, reload_bar: bool = True) -> dict[str, int]:
    base = config_dir or config_dir_path()
    layout_cfg = load_layout_config(base / "layout.toml")
    monitor_h = get_active_monitor_height()
    metrics = compute_layout_metrics(monitor_h, layout_cfg)

    metrics_path = base / "metrics.css"
    new_css = render_metrics_css(
        metrics,
        monitor_h=monitor_h,
        factor=layout_cfg.get("factor", 1.0),
    )
    css_changed = True
    if metrics_path.is_file():
        css_changed = metrics_path.read_text(encoding="utf-8") != new_css
    if css_changed:
        metrics_path.write_text(new_css, encoding="utf-8")

    cfg_path = base / "config.toml"
    cfg_changed = False
    if cfg_path.is_file():
        raw_cfg = cfg_path.read_text(encoding="utf-8")
        updated_cfg = re.sub(
            r'(class = "app-icon", src = "#ws_app_\d+_icon", size = )\d+',
            rf'\g<1>{metrics["icon_size"]}',
            raw_cfg,
        )
        if updated_cfg != raw_cfg:
            cfg_path.write_text(updated_cfg, encoding="utf-8")
            cfg_changed = True

    if reload_bar and _wait_for_ironbar(1.0):
        if cfg_changed:
            subprocess.run(
                ["ironbar", "reload"],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                check=False,
            )
            time.sleep(0.6)
            sync_once(DesktopIconResolver())
        elif css_changed:
            subprocess.run(
                ["ironbar", "style", "load-css", str(base / "style.css")],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                check=False,
            )
    return metrics


class DesktopIconResolver:
    """Resuelve clases de ventana (Hyprland) a iconos `icon:<nombre>` o `file://<ruta>`."""

    def __init__(self, search_dirs: list[Path] | None = None) -> None:
        self._search_dirs = search_dirs or [
            Path("/usr/share/applications"),
            Path("/usr/local/share/applications"),
            Path("/var/lib/flatpak/exports/share/applications"),
            Path.home() / ".local/share/applications",
            Path.home() / ".local/share/flatpak/exports/share/applications",
        ]
        self._map: dict[str, str] = {}
        self._loaded = False

    def refresh(self) -> None:
        mapping: dict[str, str] = {}
        for directory in self._search_dirs:
            if not directory.is_dir():
                continue
            for desktop_file in sorted(directory.glob("*.desktop")):
                icon = ""
                wm_class = ""
                name = ""
                in_entry = False
                try:
                    lines = desktop_file.read_text(encoding="utf-8", errors="ignore").splitlines()
                except OSError:
                    continue
                for line in lines:
                    stripped = line.strip()
                    if stripped.startswith("[") and stripped.endswith("]"):
                        in_entry = stripped == "[Desktop Entry]"
                        continue
                    if not in_entry or "=" not in stripped:
                        continue
                    key, val = stripped.split("=", 1)
                    key = key.strip()
                    val = val.strip()
                    if key == "Icon" and not icon:
                        icon = val
                    elif key == "StartupWMClass" and not wm_class:
                        wm_class = val
                    elif key == "Name" and not name:
                        name = val
                if not icon:
                    continue
                for candidate in (wm_class, desktop_file.stem, name):
                    if candidate:
                        mapping.setdefault(candidate.lower(), icon)
        self._map = mapping
        self._loaded = True

    def _format_icon(self, icon: str) -> str:
        if icon.startswith("/"):
            if Path(icon).exists():
                return f"file://{icon}"
            return DEFAULT_ICON
        return f"icon:{icon}"

    def resolve(self, app_class: str) -> str:
        if not app_class:
            return DEFAULT_ICON
        low = app_class.lower().strip()
        if low in ICON_OVERRIDES:
            return self._format_icon(ICON_OVERRIDES[low])
        if not self._loaded:
            self.refresh()
        icon = self._map.get(low)
        if not icon and low.endswith("-app"):
            icon = self._map.get(low[: -len("-app")])
        if icon:
            return self._format_icon(icon)
        return DEFAULT_ICON


@dataclass(frozen=True)
class SlotItem:
    address: str
    app_class: str
    title: str
    icon: str
    focused: bool


def build_workspace_snapshot(
    active_ws: dict[str, Any],
    clients: list[dict[str, Any]],
    resolver: DesktopIconResolver,
    max_slots: int = MAX_SLOTS,
) -> tuple[str, list[SlotItem]]:
    """Filtra únicamente las ventanas mapeadas y visibles del workspace activo."""
    ws_id = active_ws.get("id")
    ws_label = str(active_ws.get("name") or ws_id or "1")
    last_window = str(active_ws.get("lastwindow") or "").lower()

    matching: list[dict[str, Any]] = []
    for client in clients:
        c_ws = client.get("workspace") or {}
        if c_ws.get("id") != ws_id:
            continue
        if not client.get("mapped", True):
            continue
        if client.get("hidden", False):
            continue
        matching.append(client)

    matching.sort(key=lambda c: str(c.get("address") or ""))

    items: list[SlotItem] = []
    for client in matching[:max_slots]:
        address = str(client.get("address") or "")
        app_class = str(client.get("class") or client.get("initialClass") or "")
        title = str(client.get("title") or app_class or "")
        icon = resolver.resolve(app_class)
        focused = bool(last_window and address.lower() == last_window)
        items.append(
            SlotItem(
                address=address,
                app_class=app_class,
                title=title,
                icon=icon,
                focused=focused,
            )
        )
    return ws_label, items


def build_ironvars(
    ws_label: str,
    items: list[SlotItem],
    max_slots: int = MAX_SLOTS,
) -> dict[str, str]:
    vars_out: dict[str, str] = {
        "ws_id": ws_label,
        "ws_empty": "false" if items else "true",
        "ws_has_apps": "true" if items else "false",
    }
    for idx in range(max_slots):
        if idx < len(items):
            item = items[idx]
            vars_out[f"ws_app_{idx}_show"] = "true"
            vars_out[f"ws_app_{idx}_icon"] = item.icon
            vars_out[f"ws_app_{idx}_title"] = item.title
        else:
            vars_out[f"ws_app_{idx}_show"] = "false"
            vars_out[f"ws_app_{idx}_icon"] = DEFAULT_ICON
            vars_out[f"ws_app_{idx}_title"] = ""
    return vars_out


def _run_json(cmd: list[str]) -> Any:
    out = subprocess.check_output(cmd, text=True, stderr=subprocess.DEVNULL)
    return json.loads(out)


def _write_slots_state(addresses: list[str]) -> None:
    target = state_file_path()
    tmp = target.with_suffix(".tmp")
    tmp.write_text(json.dumps({"slots": addresses}), encoding="utf-8")
    tmp.replace(target)


def _set_ironvar(key: str, value: str) -> bool:
    res = subprocess.run(
        ["ironbar", "var", "set", key, value],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        check=False,
    )
    return res.returncode == 0


def sync_once(
    resolver: DesktopIconResolver,
    last_vars: dict[str, str] | None = None,
    last_focused: int | None = None,
) -> tuple[dict[str, str], int | None]:
    active_ws = _run_json(["hyprctl", "activeworkspace", "-j"])
    clients = _run_json(["hyprctl", "clients", "-j"])
    ws_label, items = build_workspace_snapshot(active_ws, clients, resolver, MAX_SLOTS)

    _write_slots_state([item.address for item in items])

    desired = build_ironvars(ws_label, items, MAX_SLOTS)
    prev = last_vars if last_vars is not None else {}
    pushed: dict[str, str] = dict(prev)

    for key, value in desired.items():
        if prev.get(key) != value:
            if _set_ironvar(key, value):
                pushed[key] = value

    focused_slot: int | None = None
    for idx, item in enumerate(items):
        if item.focused:
            focused_slot = idx
            break

    if focused_slot != last_focused:
        if last_focused is not None:
            subprocess.run(
                ["ironbar", "style", "remove-class", f"app-slot-{last_focused}", "focused"],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                check=False,
            )
        if focused_slot is not None:
            subprocess.run(
                ["ironbar", "style", "add-class", f"app-slot-{focused_slot}", "focused"],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                check=False,
            )

    return pushed, focused_slot


def _wait_for_ironbar(timeout_s: float = 15.0) -> bool:
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        res = subprocess.run(
            ["ironbar", "ping"],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            check=False,
        )
        if res.returncode == 0:
            return True
        time.sleep(0.3)
    return False


def _replace_existing_instance() -> None:
    pid_path = pid_file_path()
    if pid_path.exists():
        try:
            old_pid = int(pid_path.read_text(encoding="utf-8").strip())
        except (OSError, ValueError):
            old_pid = -1
        if old_pid > 0 and old_pid != os.getpid():
            cmdline_path = Path(f"/proc/{old_pid}/cmdline")
            if cmdline_path.exists():
                try:
                    cmdline = cmdline_path.read_text(encoding="utf-8", errors="ignore")
                except OSError:
                    cmdline = ""
                if "ws_watcher.py" in cmdline:
                    try:
                        os.kill(old_pid, signal.SIGTERM)
                        time.sleep(0.15)
                    except OSError:
                        pass
    pid_path.write_text(str(os.getpid()), encoding="utf-8")


def _socket2_path() -> Path | None:
    sig = os.environ.get("HYPRLAND_INSTANCE_SIGNATURE")
    if not sig:
        return None
    candidate = _runtime_dir() / "hypr" / sig / ".socket2.sock"
    return candidate if candidate.exists() else None


def cmd_watch() -> int:
    _replace_existing_instance()
    try:
        apply_layout(reload_bar=False)
    except Exception:
        pass
    last_monitor_h = get_active_monitor_height()
    _wait_for_ironbar(15.0)

    resolver = DesktopIconResolver()
    last_vars: dict[str, str] = {}
    last_focused: int | None = None

    try:
        last_vars, last_focused = sync_once(resolver, last_vars, last_focused)
    except Exception:
        pass

    while True:
        sock_path = _socket2_path()
        if sock_path is None:
            time.sleep(1.0)
            continue
        try:
            with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as sock:
                sock.connect(str(sock_path))
                buf = ""
                while True:
                    chunk = sock.recv(4096)
                    if not chunk:
                        break
                    buf += chunk.decode("utf-8", errors="ignore")
                    lines = buf.split("\n")
                    buf = lines.pop()
                    should_sync = False
                    check_monitor = False
                    for line in lines:
                        if ">>" not in line:
                            continue
                        event_name = line.split(">>", 1)[0].strip()
                        if event_name in RELEVANT_EVENTS:
                            should_sync = True
                        if event_name in ("focusedmon", "monitoradded", "monitorremoved"):
                            check_monitor = True
                    if check_monitor:
                        cur_h = get_active_monitor_height()
                        if abs(cur_h - last_monitor_h) >= 1.0:
                            last_monitor_h = cur_h
                            try:
                                apply_layout(reload_bar=True)
                            except Exception:
                                pass
                    if should_sync:
                        try:
                            last_vars, last_focused = sync_once(resolver, last_vars, last_focused)
                        except Exception:
                            pass
        except OSError:
            time.sleep(0.5)


def cmd_focus(slot_arg: str) -> int:
    try:
        slot = int(slot_arg)
    except ValueError:
        return 1
    state_path = state_file_path()
    if not state_path.exists():
        return 1
    try:
        data = json.loads(state_path.read_text(encoding="utf-8"))
        slots = data.get("slots") or []
    except (OSError, json.JSONDecodeError):
        return 1
    if slot < 0 or slot >= len(slots):
        return 1
    addr = str(slots[slot] or "").strip()
    if not addr:
        return 1
    res = subprocess.run(
        ["hyprctl", "dispatch", "focuswindow", f"address:{addr}"],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        check=False,
    )
    return res.returncode


def main(argv: list[str]) -> int:
    if len(argv) < 2:
        print("Uso: ws_watcher.py <watch|sync|focus SLOT|apply-layout>", file=sys.stderr)
        return 2
    cmd = argv[1]
    if cmd == "watch":
        return cmd_watch()
    if cmd == "sync":
        resolver = DesktopIconResolver()
        sync_once(resolver)
        return 0
    if cmd == "apply-layout":
        metrics = apply_layout(reload_bar=True)
        print(json.dumps(metrics))
        return 0
    if cmd == "focus" and len(argv) >= 3:
        return cmd_focus(argv[2])
    print("Uso: ws_watcher.py <watch|sync|focus SLOT|apply-layout>", file=sys.stderr)
    return 2


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
