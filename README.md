# MinimalistDots_Rs

Dotfiles para Hyprland sobre CachyOS/Arch con una capa de desarrollo asistido por IA que corre en mi propia CPU (Ryzen 5 5600G, 32 GB de RAM). Migrado a Rust para máxima velocidad y un solo binario.

## Características

- **Entorno de escritorio**: Hyprland + **GPUI** (Rust + Wayland `layer-shell`) servido desde un único demonio residente (`md launcher --daemon`, socket `$XDG_RUNTIME_DIR/md-ui.sock`) para menús, notificaciones en vivo, reloj, mezclador de audio/OSD, Pomodoro, selector de fondos y bienvenida. Ironbar actúa como barra inferior.
- **IA local**: `md ai` levanta modelos con llama.cpp (`llama-server`) y los expone con una API compatible con OpenAI + tool calling. Mide rendimiento real con `llama-bench` y conecta OpenCode al modelo local. `ai-code` pregunta si abrir Claude Code (suscripción Pro) u OpenCode (modelos locales).
- **Plantillas**: `AGENTS.md`, `SPEC.md` y `tasks.md` que separan las tareas delegadas de las guiadas (`/guiada`): el agente ejecuta ambas; en las guiadas explica y demuestra, y la persona decide y confirma. Revisión humana de cada cambio.
- **Instalador modular** en Python (uv) con pasos ordenados, menús fuzzy y 7 idiomas (es, en, fr, pt, de, it, zh). Catálogos TOML en `lang/`.
- **Servicios en Lua** para Hyprland (reloj, notificaciones, bienvenida, etc.) y windowrules con `hyprland.lib.rules`.
- **Herramientas incluidas**: grabador de pantalla (gpu-screen-recorder), capturas con grimblast, OCR/QR, portapapeles, pomodoro, gestión de procesos, cambio de idioma en vivo, bienvenida en el primer arranque.

## Comandos (`md`)

| Comando | Descripción |
|---|---|
| `md launcher` | Lanzador de aplicaciones en GPUI (superior centrado) |
| `md wallpaper [--random]` | Selector centrado de fondos con buscador, vista previa cacheada y modo aleatorio por intervalo |
| `md binds` | Visor de atajos de teclado sobre Ironbar con búsqueda, categorías y copia |
| `md emoji` | Selector de emojis en cuadrícula 2D con categorías y vista previa |
| `md language` | Selector compacto de idioma en vivo sobre Ironbar |
| `md welcome [--toggle]` | Pantalla de bienvenida centrada (accesos rápidos, novedades y estado de arranque) |
| `md notify …` | Servidor D-Bus, toasts en vivo GPUI, historial lateral derecho y no-molestar |
| `md volume [accion]` | OSD interactivo y mezclador completo (salida, micrófono y dispositivos PipeWire) |
| `md pomodoro …` | Temporizador compacto sobre Ironbar + tarjeta de descanso centrada |
| `md clock [--color]` | Reloj de escritorio persistente en GPUI (capa `Bottom`, lado izquierdo) |
| `md clip` / `md process` | Portapapeles y gestor de procesos sobre Ironbar |
| `md menu …` | Menú `dmenu` genérico síncrono en GPUI |
| `md record snip/monitor/toggle` | Grabación de pantalla (área o completa) |
| `md shot …` | Capturas (pantalla, área, congelado, OCR, QR) |
| `md ai …` | IA local: modelos GGUF, `llama-server`, diagnóstico; `ai-code` abre Antigravity/IDE |

## Arquitectura

- `md-core/` — lógica pura, filtros, estado y métricas adaptativas concéntricas (sin I/O).
- `md/` — demonio unificado GPUI (`ui_host`), vistas nativas, D-Bus y subcomandos CLI.
- `lang/` — catálogos i18n en 7 idiomas (`es`, `en`, `de`, `fr`, `it`, `pt`, `zh`) validados por tests.
- `dotfiles/` — configuraciones de Hyprland, Ironbar, servicios Lua y plantillas de IA.
- `installer/` — instalador Python (pasos en `steps/`, rutas en `paths.py`).

## Requisitos

- CachyOS/Arch Linux, Hyprland 0.57+
- Rust (rustup), Python 3.12+ (uv), base-devel
- Paquetes: ver `packages.toml`

## Instalación

```bash
git clone https://github.com/David-Peralta-Rd/MinimalistDots_Rs
cd MinimalistDots_Rs
bash install.sh
```

## Desarrollo

```bash
# Compilar
cargo build --release -p md

# Instalar binario (evita "Text file busy")
cp target/release/md /tmp/opencode/md.new && mv -f /tmp/opencode/md.new ~/.local/bin/md

# Lints y tests
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cargo test --workspace
uv run pytest installer/tests
```

## Licencia

MIT
