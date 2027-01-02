# CHANGELOG.md
# Changelog
Formato [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) · [SemVer](https://semver.org/lang/es/).

## [Unreleased]
### Changed
- Migración completa de toda la interfaz de escritorio de QuickShell/QML a **GPUI 0.3.0** nativo (`Wayland layer-shell`) unificado en `md launcher --daemon` (`md/src/ui_host.rs`) con `GpuiTheme`, `ListViewport` y bordes concéntricos matemáticos.
- Selector de fondos (`md wallpaper`) centrado con buscador, vista previa grande cacheada en JPEG y rotación aleatoria programable; `md volume` ampliado con OSD arrastrable y mezclador completo de salida, micrófono y dispositivos PipeWire; `md notify serve`, `md clock` y `md pomodoro` integrados como ranuras independientes del demonio GPUI.
- Plantilla de proyectos IA: las tareas `[YO]` pasan a `[GUIADA]` (el agente ejecuta, explica y demuestra; la persona decide y confirma), con el comando nuevo `/guiada <ID>`.
### Removed
- Eliminado por completo `dotfiles/quickshell/`, `md/src/quickshell.rs`, `generate_quickshell_palette` en el instalador y las dependencias `quickshell`/`qt6-declarative` del grupo `core` en `packages.toml`.
### Added
- Estructura base: `installer/` (uv), `md/`, `md-core/`, `md-ui/` (Cargo), `lang/`, `theme/`, `packages.toml`.
- Descubrimiento automático de pasos con `ORDER`; contrato `import-linter` de independencia.
- CI de Python y Rust.
- Migración completa de los scripts bash/Quickshell a Rust (`md`): launcher, menu, volume, shot, record, wallpaper, process, binds, clip, pomodoro, clock, notificaciones, IA (`md ai menu`/`md ai dev`), idioma en runtime.
- Catálogos `lang/es.toml` y `lang/en.toml` con claves `[escritorio]` para menús y notificaciones.
