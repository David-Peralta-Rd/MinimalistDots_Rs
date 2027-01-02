# ADR-0003: UI con QuickShell (layer-shell)

**Estado**: Reemplazado (Superseded) por **GPUI 0.3.0** nativo con Wayland `layer-shell`.

Originalmente se migró de Slint a QuickShell (QML), pero la interfaz completa ahora vive en Rust dentro del demonio residente unificado `md launcher --daemon` (`md/src/ui_host.rs`):

- El posicionamiento y anclaje se definen en cada vista GPUI con `LayerShellOptions` y métricas adaptativas concéntricas en `md-core`.
- No se usan windowrules de Hyprland para ventanas `md.*`.
- El tema visual vive en `theme/palette.toml` y se expone mediante `md/src/gpui_theme.rs` (`GpuiTheme`).
- `dotfiles/quickshell/` y `md/src/quickshell.rs` fueron eliminados.
