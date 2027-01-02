//! Subcomando `pomodoro`: temporizador de concentración/descanso nativo en GPUI.
//!
//! La máquina de estados vive en `md_core::Pomodoro`, las métricas adaptativas
//! en `md_core::PomodoroMetrics`, y la ventana persistente vive dentro del
//! demonio residente (`crate::ui_host`).
//! - En concentración o descanso minimizado: tarjeta compacta justo encima de
//!   Ironbar (`Anchor::BOTTOM`, `bottom_margin`), discreta en reposo y nítida
//!   al pasar el ratón.
//! - En descanso: tarjeta grande centrada (`Anchor::empty()`).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use clap::Subcommand;
use gpui::{
    AppContext, AsyncApp, Bounds, Context, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Window,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, div,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point, px, size,
};
use md_core::{MenuEntry, Phase, Pomodoro, PomodoroMetrics};

use crate::gpui_theme::GpuiTheme;
use crate::i18n::Texts;
use crate::menu::{MenuResult, run_entries};
use crate::ui_host::{self, HostState};
use crate::util::notify_send;

// --- Sonido de aviso (se cambia solo aquí, no hay menú) ---------------------
// `SOUND_URL`: audio que se descarga UNA vez a la caché; si no es mp3 se convierte
// con ffmpeg. `SOUND_FILE` (ruta a un audio propio) tiene prioridad. Ambos vacíos
// = sin sonido.
const SOUND_URL: &str = "https://download1475.mediafire.com/cirn7tsn2klgi3OfPehbRNAhnBao4EQj-Re1tLo08QkgHbasLe3EtM0V91BmshvhEBI-rUF0pbHv1m0H8KVC1NZ0XyRuaVPx9MShSEyEazahNgEYrwvALEsnlm7Q0BSQEtrQEXThlpC9QGBSx3b43OZLB34H04sNjwOG9I5yoZJvkYU/6chtw5jvqdqjss6/sound_garage_funky_loop.mp3";
const SOUND_FILE: &str = "";
const SOUND_VOLUME: u32 = 70;
const SOUND_MAX_SECONDS: u32 = 10;

/// Acción del subcomando `pomodoro`.
#[derive(Debug, Clone, Subcommand)]
pub enum PomodoroCommand {
    /// Inicia o detiene el temporizador (o cancela las preguntas abiertas).
    Toggle,
    /// Pregunta los tiempos e inicia.
    Start,
    /// Detiene el temporizador en curso.
    Stop,
    /// Reproduce el sonido de aviso (para probarlo).
    Sound,
    /// Prueba rápida: 6 s de concentración y 20 s de descanso.
    Test,
    /// (interno) ejecuta el widget del temporizador.
    #[command(hide = true)]
    Serve {
        /// Segundos de concentración.
        #[arg(long)]
        focus: u32,
        /// Segundos de descanso.
        #[arg(long)]
        brk: u32,
        /// Número de sesiones.
        #[arg(long)]
        sessions: u32,
    },
}

/// Despacha el subcomando.
pub fn run(command: PomodoroCommand) -> Result<(), Box<dyn std::error::Error>> {
    match command {
        PomodoroCommand::Toggle => toggle(),
        PomodoroCommand::Start => start(),
        PomodoroCommand::Stop => stop(),
        PomodoroCommand::Sound => {
            play_sound();
            Ok(())
        }
        PomodoroCommand::Test => test(),
        PomodoroCommand::Serve {
            focus,
            brk,
            sessions,
        } => serve(focus, brk, sessions),
    }
}

// =============================================================================
// Control (toggle / start / stop / test)
// =============================================================================

/// Mismo atajo: cancela las preguntas abiertas, o apaga el temporizador, o inicia.
fn toggle() -> Result<(), Box<dyn std::error::Error>> {
    if prompt_alive() {
        cancel_prompt();
        return Ok(());
    }
    if widget_running() {
        stop()?;
        let texts = Texts::load();
        notify_send(
            "Pomodoro",
            2500,
            &texts.t("escritorio.pomodoro_detenido"),
            "",
        );
    } else {
        start()?;
    }
    Ok(())
}

/// Pregunta concentración/descanso/sesiones e inicia.
fn start() -> Result<(), Box<dyn std::error::Error>> {
    if widget_running() {
        let texts = Texts::load();
        notify_send(
            "Pomodoro",
            2500,
            &texts.t("escritorio.pomodoro_ya_activo"),
            "",
        );
        return Ok(());
    }

    let texts = Texts::load();
    write_prompt_pid();

    let focus = ask(
        &texts,
        "escritorio.pomodoro_concentracion",
        &[25, 15, 20, 30, 45, 50, 60, 90],
    );
    let Some(focus) = focus else {
        clear_prompt_pid();
        return Ok(());
    };
    let brk = ask(
        &texts,
        "escritorio.pomodoro_descanso",
        &[5, 3, 10, 15, 20, 30],
    );
    let Some(brk) = brk else {
        clear_prompt_pid();
        return Ok(());
    };
    let sessions = ask(
        &texts,
        "escritorio.pomodoro_sesiones",
        &[4, 1, 2, 3, 5, 6, 8],
    );
    clear_prompt_pid();
    let Some(sessions) = sessions else {
        return Ok(());
    };

    launch(focus * 60, brk * 60, sessions)
}

/// Detiene el temporizador y corta el sonido.
fn stop() -> Result<(), Box<dyn std::error::Error>> {
    stop_sound();
    ui_host::send_if_running("pomodoro:stop");
    let texts = Texts::load();
    notify_send(
        "Pomodoro",
        2500,
        &texts.t("escritorio.pomodoro_detenido"),
        "",
    );
    Ok(())
}

/// Prueba rápida para ver la tarjeta de descanso sin esperar 25 minutos.
fn test() -> Result<(), Box<dyn std::error::Error>> {
    stop_sound();
    ui_host::send_if_running("pomodoro:stop");
    let texts = Texts::load();
    notify_send(
        "Pomodoro",
        2500,
        &texts.t("escritorio.pomodoro_prueba"),
        &texts.t("escritorio.pomodoro_prueba_cuerpo"),
    );
    launch(6, 20, 2)
}

/// Compatibilidad con `md pomodoro serve`: delega en el demonio GPUI residente.
fn serve(focus: u32, brk: u32, sessions: u32) -> Result<(), Box<dyn std::error::Error>> {
    launch(focus, brk, sessions)
}

/// Reproduce el sonido en un subproceso desacoplado (usado al cambiar de fase).
pub(crate) fn spawn_sound_detached() {
    let Ok(exe) = current_exe() else {
        return;
    };
    let _ = Command::new(exe)
        .args(["pomodoro", "sound"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

/// Corta el sonido activo (invocado desde la UI GPUI).
pub(crate) fn stop_sound_public() {
    stop_sound();
}

const PREFERRED_MONO_FONTS: &[&str] = &[
    "Noto Sans Mono",
    "Noto Sans Mono Black",
    "JetBrainsMono Nerd Font",
    "JetBrainsMono Nerd Font Mono",
    "JetBrains Mono",
    "DejaVu Sans Mono",
    "Liberation Mono",
];

fn resolve_mono_font(cx: &Context<PomodoroView>) -> Option<SharedString> {
    let available = cx.text_system().all_font_names();
    PREFERRED_MONO_FONTS
        .iter()
        .find(|wanted| available.iter().any(|name| name == *wanted))
        .map(|name| SharedString::from(*name))
}

/// Abre la ventana de Pomodoro (compacta sobre Ironbar o tarjeta de descanso centrada).
pub(crate) async fn open_window(
    cx: &mut AsyncApp,
    state: &HostState,
    shared: Arc<Mutex<Pomodoro>>,
    big_break: bool,
) -> Option<WindowHandle<PomodoroView>> {
    let monitor = ui_host::focused_monitor_geometry();
    let (display_id, screen_w, screen_h) =
        cx.update(|cx| ui_host::resolve_target_display(cx, monitor));
    let metrics = PomodoroMetrics::from_screen(screen_w, screen_h);
    let theme = state.theme;
    let texts = state.texts.clone();

    let (win_w, win_h, namespace, anchor, margin) = if big_break {
        (
            metrics.big_width,
            metrics.big_height,
            "md.pomodoro.break",
            Anchor::empty(),
            None,
        )
    } else {
        (
            metrics.small_width,
            metrics.small_height,
            "md.pomodoro.small",
            Anchor::BOTTOM,
            Some((px(0.0), px(0.0), px(metrics.bottom_margin), px(0.0))),
        )
    };

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(px(0.0), px(0.0)),
            size: size(px(win_w), px(win_h)),
        })),
        titlebar: None,
        focus: false,
        show: true,
        display_id,
        app_id: Some(namespace.to_owned()),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: namespace.to_owned(),
            layer: Layer::Overlay,
            anchor,
            exclusive_zone: Some(px(0.0)),
            exclusive_edge: None,
            margin,
            keyboard_interactivity: KeyboardInteractivity::None,
        }),
        ..Default::default()
    };

    let task = cx.update(|cx| {
        cx.open_window(options, move |_window, cx| {
            cx.new(|cx| PomodoroView::new(shared, big_break, theme, metrics, texts, cx))
        })
    });

    task.await.ok()
}

/// Vista GPUI del temporizador Pomodoro (compacta o descanso centrado).
pub(crate) struct PomodoroView {
    shared: Arc<Mutex<Pomodoro>>,
    big_break: bool,
    hovered: bool,
    font_family: Option<SharedString>,
    theme: GpuiTheme,
    metrics: PomodoroMetrics,
    texts: Texts,
}

impl PomodoroView {
    fn new(
        shared: Arc<Mutex<Pomodoro>>,
        big_break: bool,
        theme: GpuiTheme,
        metrics: PomodoroMetrics,
        texts: Texts,
        cx: &mut Context<Self>,
    ) -> Self {
        let font_family = resolve_mono_font(cx);
        Self {
            shared,
            big_break,
            hovered: false,
            font_family,
            theme,
            metrics,
            texts,
        }
    }

    /// Solicita repintado tras cada tick del demonio.
    pub(crate) fn notify_refresh(&mut self, cx: &mut Context<Self>) {
        cx.notify();
    }

    fn toggle_pause(&mut self, cx: &mut Context<Self>) {
        if let Ok(mut p) = self.shared.lock() {
            p.toggle_pause();
        }
        cx.notify();
    }

    fn restart_phase(&mut self) {
        if let Ok(mut p) = self.shared.lock() {
            p.restart_phase();
        }
        std::thread::spawn(|| {
            ui_host::send_if_running("pomodoro:sync");
        });
    }

    fn minimize_break(&mut self) {
        if let Ok(mut p) = self.shared.lock() {
            p.collapse();
        }
        std::thread::spawn(|| {
            ui_host::send_if_running("pomodoro:sync");
        });
    }

    fn expand_if_minimized_break(&mut self) {
        let should_sync = if let Ok(mut p) = self.shared.lock() {
            if matches!(p.phase(), Phase::Break) && p.collapsed() {
                p.expand();
                true
            } else {
                false
            }
        } else {
            false
        };
        if should_sync {
            std::thread::spawn(|| {
                ui_host::send_if_running("pomodoro:sync");
            });
        }
    }

    fn stop_timer(&mut self) {
        let msg = self.texts.t("escritorio.pomodoro_detenido");
        std::thread::spawn(move || {
            stop_sound_public();
            ui_host::send_if_running("pomodoro:stop");
            notify_send("Pomodoro", 2500, &msg, "");
        });
    }

    fn render_small(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let m = self.metrics;
        let t = self.theme;
        let (clock_text, session_text, pct, paused, is_break) = self
            .shared
            .lock()
            .map(|p| {
                (
                    p.clock_text(),
                    format!("{}/{}", p.session(), p.total()),
                    p.pct(),
                    p.paused(),
                    matches!(p.phase(), Phase::Break),
                )
            })
            .unwrap_or_else(|_| ("00:00".to_owned(), "1/1".to_owned(), 0, false, false));

        let fill_w = ((pct.min(100) as f32 / 100.0) * m.small_bar_width).round();
        let time_color = if paused {
            t.subtext
        } else if is_break {
            t.danger_text
        } else {
            t.text
        };

        let mut time_el = div()
            .w_full()
            .text_size(px(m.small_font_time))
            .font_weight(FontWeight::BLACK)
            .text_color(time_color)
            .whitespace_nowrap();
        if let Some(ref family) = self.font_family {
            time_el = time_el.font_family(family.clone());
        }

        let left_area = div()
            .id("pomodoro-small-info")
            .on_click(cx.listener(|view, _ev, _win, _cx| {
                view.expand_if_minimized_break();
            }))
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .items_center()
            .justify_center()
            .gap(px(2.0))
            .child(time_el.child(clock_text))
            .child(
                div()
                    .text_size(px(m.small_font_session))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.subtext)
                    .whitespace_nowrap()
                    .child(session_text),
            )
            .child(
                div()
                    .w(px(m.small_bar_width))
                    .h(px(3.0))
                    .rounded_full()
                    .bg(t.slot_idle_bg)
                    .overflow_hidden()
                    .child(
                        div()
                            .w(px(fill_w))
                            .h_full()
                            .rounded_full()
                            .bg(t.danger_text),
                    ),
            );

        let pause_glyph = if paused { "▶" } else { "❚❚" };
        let controls = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(px(m.small_btn_w))
            .justify_center()
            .gap(px(3.0))
            .child(
                div()
                    .id("pomodoro-small-pause")
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(m.small_btn_w))
                    .h(px(m.small_btn_h))
                    .rounded(px(m.small_radius_btn))
                    .bg(t.slot_idle_bg)
                    .text_size(px(8.0))
                    .text_color(t.text)
                    .hover(move |s| s.bg(t.slot_hover_bg))
                    .on_click(cx.listener(|view, _ev, _win, cx| {
                        view.toggle_pause(cx);
                    }))
                    .child(pause_glyph),
            )
            .child(
                div()
                    .id("pomodoro-small-restart")
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(m.small_btn_w))
                    .h(px(m.small_btn_h))
                    .rounded(px(m.small_radius_btn))
                    .bg(t.slot_idle_bg)
                    .text_size(px(9.0))
                    .text_color(t.text)
                    .hover(move |s| s.bg(t.slot_hover_bg))
                    .on_click(cx.listener(|view, _ev, _win, _cx| {
                        view.restart_phase();
                    }))
                    .child("↻"),
            )
            .child(
                div()
                    .id("pomodoro-small-stop")
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(m.small_btn_w))
                    .h(px(m.small_btn_h))
                    .rounded(px(m.small_radius_btn))
                    .bg(t.slot_idle_bg)
                    .text_size(px(8.0))
                    .text_color(t.subtext)
                    .hover(move |s| s.bg(t.danger_hover_bg).text_color(t.danger_text))
                    .on_click(cx.listener(|view, _ev, _win, _cx| {
                        view.stop_timer();
                    }))
                    .child("✕"),
            );

        let inner = div()
            .flex()
            .flex_row()
            .items_center()
            .size_full()
            .min_w_0()
            .p(px(m.small_inner_pad))
            .gap(px(6.0))
            .rounded(px(m.small_radius_inner))
            .border_1()
            .bg(t.inner_bg)
            .border_color(if paused {
                t.slot_idle_border
            } else if is_break {
                t.danger_border
            } else {
                t.inner_border
            })
            .child(left_area)
            .child(controls);

        div()
            .id("pomodoro-small-outer")
            .on_hover(cx.listener(|view, hovered: &bool, _win, cx| {
                if view.hovered != *hovered {
                    view.hovered = *hovered;
                    cx.notify();
                }
            }))
            .flex()
            .size_full()
            .opacity(if self.hovered { 1.0 } else { 0.45 })
            .p(px(m.small_frame_gap))
            .rounded(px(m.small_radius_outer))
            .border_1()
            .bg(t.outer_bg)
            .border_color(t.outer_border)
            .child(inner)
    }

    fn render_big_break(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let m = self.metrics;
        let t = self.theme;
        let (clock_text, session_text, pct, paused) = self
            .shared
            .lock()
            .map(|p| {
                (
                    p.clock_text(),
                    format!("{}/{}", p.session(), p.total()),
                    p.pct(),
                    p.paused(),
                )
            })
            .unwrap_or_else(|_| ("00:00".to_owned(), "1/1".to_owned(), 0, false));

        let fill_w = ((pct.min(100) as f32 / 100.0) * m.big_bar_width).round();
        let heading = if paused {
            self.texts.t("escritorio.pomodoro_en_pausa")
        } else {
            self.texts.t("escritorio.pomodoro_descansar")
        };
        let pause_label = if paused {
            self.texts.t("escritorio.pomodoro_reanudar")
        } else {
            self.texts.t("escritorio.pomodoro_pausar")
        };

        let mut time_el = div()
            .text_size(px(m.big_font_time))
            .font_weight(FontWeight::BLACK)
            .text_color(if paused { t.subtext } else { t.text })
            .whitespace_nowrap();
        if let Some(ref family) = self.font_family {
            time_el = time_el.font_family(family.clone());
        }

        let btn = |id: &'static str, label: String, danger: bool| {
            div()
                .id(id)
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .justify_center()
                .h(px(m.big_btn_height))
                .px(px(6.0))
                .rounded(px(m.big_radius_control))
                .border_1()
                .bg(if danger { t.danger_bg } else { t.slot_idle_bg })
                .border_color(if danger {
                    t.danger_border
                } else {
                    t.slot_idle_border
                })
                .text_size(px(m.big_font_normal * 0.92))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if danger { t.danger_text } else { t.text })
                .hover(move |s| {
                    if danger {
                        s.bg(t.danger_hover_bg)
                    } else {
                        s.bg(t.slot_hover_bg).border_color(t.slot_hover_border)
                    }
                })
                .whitespace_nowrap()
                .truncate()
                .child(label)
        };

        let inner = div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .size_full()
            .min_w_0()
            .p(px(m.big_inner_pad))
            .gap(px(10.0))
            .rounded(px(m.big_radius_inner))
            .border_1()
            .bg(t.inner_bg)
            .border_color(if paused {
                t.slot_idle_border
            } else {
                t.danger_border
            })
            .child(
                div()
                    .text_size(px(m.big_font_title))
                    .font_weight(FontWeight::BOLD)
                    .text_color(if paused { t.subtext } else { t.danger_text })
                    .truncate()
                    .child(heading),
            )
            .child(time_el.child(clock_text))
            .child(
                div()
                    .text_size(px(m.big_font_normal))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.subtext)
                    .child(session_text),
            )
            .child(
                div()
                    .text_size(px(m.big_font_normal))
                    .text_color(t.subtext)
                    .truncate()
                    .child(self.texts.t("escritorio.pomodoro_levantate")),
            )
            .child(
                div()
                    .w(px(m.big_bar_width))
                    .h(px(6.0))
                    .rounded_full()
                    .bg(t.slot_idle_bg)
                    .overflow_hidden()
                    .child(
                        div()
                            .w(px(fill_w))
                            .h_full()
                            .rounded_full()
                            .bg(t.danger_text),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .w_full()
                    .gap(px(8.0))
                    .child(
                        btn("pomodoro-big-pause", pause_label, false).on_click(cx.listener(
                            |view, _ev, _win, cx| {
                                view.toggle_pause(cx);
                            },
                        )),
                    )
                    .child(
                        btn(
                            "pomodoro-big-restart",
                            self.texts.t("escritorio.pomodoro_reiniciar"),
                            false,
                        )
                        .on_click(cx.listener(|view, _ev, _win, _cx| {
                            view.restart_phase();
                        })),
                    )
                    .child(
                        btn(
                            "pomodoro-big-minimize",
                            self.texts.t("escritorio.pomodoro_minimizar"),
                            false,
                        )
                        .on_click(cx.listener(|view, _ev, _win, _cx| {
                            view.minimize_break();
                        })),
                    )
                    .child(
                        btn(
                            "pomodoro-big-stop",
                            self.texts.t("escritorio.pomodoro_detener"),
                            true,
                        )
                        .on_click(cx.listener(|view, _ev, _win, _cx| {
                            view.stop_timer();
                        })),
                    ),
            );

        div()
            .id("pomodoro-big-outer")
            .flex()
            .size_full()
            .p(px(m.big_frame_gap))
            .rounded(px(m.big_radius_outer))
            .border_1()
            .bg(t.outer_bg)
            .border_color(t.outer_border)
            .child(inner)
    }
}

impl Render for PomodoroView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.big_break {
            self.render_big_break(cx).into_any_element()
        } else {
            self.render_small(cx).into_any_element()
        }
    }
}

// Texto "Sesión X de Y" con los marcadores ya sustituidos.
// =============================================================================
// Preguntas (menú dmenu reutilizado)
// =============================================================================

/// Pregunta un número eligiendo entre `options` (o tecleándolo). `None` al cancelar.
fn ask(texts: &Texts, key: &str, options: &[u32]) -> Option<u32> {
    let entries: Vec<MenuEntry> = options
        .iter()
        .map(|n| MenuEntry::new(n.to_string()))
        .collect();

    match run_entries(
        &entries,
        &texts.t(key),
        false,
        false,
        true,
        None,
        None,
        Some(400),
        Some(300),
    )
    .ok()?
    {
        MenuResult::Selected(index) => options.get(index).copied(),
        MenuResult::Typed(query) => query.trim().parse().ok().filter(|n| (1..=999).contains(n)),
        _ => None,
    }
}

// =============================================================================
// Procesos y estado
// =============================================================================

/// Directorio de estado (`$XDG_RUNTIME_DIR` o `/tmp`, con sufijo de usuario).
fn state_dir() -> PathBuf {
    let user = std::env::var("USER").unwrap_or_default();
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join(format!("minimalistdots-pomodoro-{user}"))
}

/// Directorio de caché del sonido descargado.
fn sound_cache_dir() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("minimalistdots/pomodoro")
}

/// Ruta del binario actual (`~/.local/bin/md` instalado, o `target/…/md` en dev).
fn current_exe() -> Result<PathBuf, std::io::Error> {
    std::env::current_exe()
}

/// Lanza el temporizador Pomodoro dentro del demonio residente GPUI.
fn launch(focus: u32, brk: u32, sessions: u32) -> Result<(), Box<dyn std::error::Error>> {
    let cmd = format!("pomodoro:start:{focus}:{brk}:{sessions}");
    let init = format!("pomodoro:{focus}:{brk}:{sessions}");
    ui_host::trigger_or_spawn(&cmd, &init)
}

/// Lee un PID guardado en `state_dir()/name`.
fn read_pid(name: &str) -> Option<u32> {
    let text = std::fs::read_to_string(state_dir().join(name)).ok()?;
    text.trim().parse().ok()
}

/// ¿El proceso `pid` sigue vivo y es un `md pomodoro`? (evita PID reciclados).
fn pid_alive(pid: u32) -> bool {
    std::fs::read(format!("/proc/{pid}/cmdline"))
        .map(|bytes| bytes.windows(8).any(|w| w == b"pomodoro".as_slice()))
        .unwrap_or(false)
}

/// ¿Hay un temporizador (widget) en curso en el demonio GPUI?
fn widget_running() -> bool {
    ui_host::query_if_running("pomodoro:status").as_deref() == Some("running")
}

/// ¿Hay preguntas abiertas (proceso `start` esperando respuesta)?
fn prompt_alive() -> bool {
    read_pid("prompt.pid").is_some_and(pid_alive)
}

/// Cancela las preguntas abiertas matando al proceso que las muestra.
fn cancel_prompt() {
    if let Some(pid) = read_pid("prompt.pid") {
        let _ = Command::new("kill").arg(pid.to_string()).status();
    }
    let _ = std::fs::remove_file(state_dir().join("prompt.pid"));
}

/// Marca este proceso como el que muestra las preguntas.
fn write_prompt_pid() {
    std::fs::create_dir_all(state_dir()).ok();
    let _ = std::fs::write(
        state_dir().join("prompt.pid"),
        std::process::id().to_string(),
    );
}

/// Quita la marca de preguntas abiertas.
fn clear_prompt_pid() {
    let _ = std::fs::remove_file(state_dir().join("prompt.pid"));
}

// =============================================================================
// Sonido
// =============================================================================

/// Reproduce el aviso (desacoplado) desde el widget al cambiar de fase.
/// Reproduce el aviso en primer plano (subcomando `sound`). Escribe su PID en
/// `sound.pid` para que `stop` pueda cortarlo.
fn play_sound() {
    let Some(file) = ensure_sound() else {
        return;
    };
    let Some(player) = build_player(&file) else {
        return;
    };

    stop_sound();
    std::fs::create_dir_all(state_dir()).ok();
    let _ = std::fs::write(
        state_dir().join("sound.pid"),
        std::process::id().to_string(),
    );

    let max = SOUND_MAX_SECONDS.to_string();
    let _ = Command::new("timeout").arg(&max).args(&player).status();

    if read_pid("sound.pid") == Some(std::process::id()) {
        let _ = std::fs::remove_file(state_dir().join("sound.pid"));
    }
}

/// Corta el sonido en curso (si lo hay).
fn stop_sound() {
    if let Some(pid) = read_pid("sound.pid") {
        let _ = Command::new("kill").arg(pid.to_string()).status();
    }
    let _ = std::fs::remove_file(state_dir().join("sound.pid"));
}

/// Devuelve la ruta del audio listo para reproducir (descargándolo/convirtiéndolo
/// si hace falta), o `None` si no hay sonido configurado o falla la descarga.
fn ensure_sound() -> Option<PathBuf> {
    if !SOUND_FILE.is_empty() && Path::new(SOUND_FILE).is_file() {
        return Some(PathBuf::from(SOUND_FILE));
    }
    if SOUND_URL.is_empty() {
        return None;
    }

    let cache = sound_cache_dir();
    std::fs::create_dir_all(&cache).ok()?;
    let key = url_key(SOUND_URL);
    let out = cache.join(format!("alarm-{key}.mp3"));
    if out.is_file() {
        return Some(out);
    }
    if let Some(raw) = existing_raw(&cache, &key) {
        return Some(raw);
    }

    let tmp = cache.join(format!("alarm-{key}.download"));
    let downloaded = Command::new("curl")
        .args([
            "-fL",
            "--retry",
            "3",
            "--connect-timeout",
            "15",
            "--max-time",
            "90",
            "-sS",
            "-A",
            "MinimalistDots-pomodoro/1.0",
            "-o",
        ])
        .arg(&tmp)
        .arg(SOUND_URL)
        .status()
        .is_ok_and(|status| status.success());
    if !downloaded {
        let _ = std::fs::remove_file(&tmp);
        return None;
    }

    if is_mp3(&tmp) {
        std::fs::rename(&tmp, &out).ok()?;
        return Some(out);
    }

    if command_exists("ffmpeg") {
        let max = (SOUND_MAX_SECONDS + 2).to_string();
        let ok = Command::new("ffmpeg")
            .args(["-nostdin", "-loglevel", "error", "-y", "-i"])
            .arg(&tmp)
            .args(["-vn", "-t", &max, "-codec:a", "libmp3lame", "-q:a", "4"])
            .arg(&out)
            .status()
            .is_ok_and(|status| status.success());
        if ok {
            let _ = std::fs::remove_file(&tmp);
            return Some(out);
        }
        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_file(&out);
        return None;
    }

    // Sin ffmpeg: se conserva tal cual (lo reproducen mpv/ffplay/cvlc).
    let raw = cache.join(format!("alarm-{key}.raw.{}", extension_of(SOUND_URL)));
    std::fs::rename(&tmp, &raw).ok()?;
    Some(raw)
}

/// Ruta de un `alarm-<key>.raw.*` ya descargado (sin ffmpeg).
fn existing_raw(cache: &Path, key: &str) -> Option<PathBuf> {
    let prefix = format!("alarm-{key}.raw.");
    for entry in std::fs::read_dir(cache).ok()?.flatten() {
        if entry.file_name().to_string_lossy().starts_with(&prefix) {
            return Some(entry.path());
        }
    }
    None
}

/// ¿Es un mp3? Por cabecera: `ID3` o sincronía MPEG (`FF Ex`/`FF Fx`).
fn is_mp3(path: &Path) -> bool {
    use std::io::Read;

    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut head = [0u8; 3];
    let n = file.read(&mut head).ok().unwrap_or(0);
    if n == 3 && &head == b"ID3" {
        return true;
    }
    n >= 2 && head[0] == 0xFF && (head[1] & 0xE0) == 0xE0
}

/// Extensión del archivo de la URL (acotada a 2–4 letras/dígitos).
fn extension_of(url: &str) -> String {
    let path = url.split('?').next().unwrap_or(url);
    let ext = Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("audio");
    if (2..=4).contains(&ext.len()) && ext.bytes().all(|b| b.is_ascii_alphanumeric()) {
        ext.to_owned()
    } else {
        "audio".to_owned()
    }
}

/// Comando del reproductor disponible, según el formato y lo instalado.
fn build_player(file: &Path) -> Option<Vec<String>> {
    let path = file.display().to_string();
    let vol = SOUND_VOLUME.to_string();

    let is_mp3 = file.extension().and_then(|ext| ext.to_str()) == Some("mp3");
    if is_mp3 && command_exists("mpg123") {
        // mpg123: 32768 = 100 %.
        let scale = (32768 * SOUND_VOLUME / 100).to_string();
        return Some(vec!["mpg123".into(), "-q".into(), "-f".into(), scale, path]);
    }
    if command_exists("mpv") {
        return Some(vec![
            "mpv".into(),
            "--no-video".into(),
            "--really-quiet".into(),
            "--no-terminal".into(),
            format!("--volume={vol}"),
            path,
        ]);
    }
    if command_exists("ffplay") {
        return Some(vec![
            "ffplay".into(),
            "-nodisp".into(),
            "-autoexit".into(),
            "-loglevel".into(),
            "quiet".into(),
            "-volume".into(),
            vol,
            path,
        ]);
    }
    if command_exists("cvlc") {
        return Some(vec![
            "cvlc".into(),
            "--play-and-exit".into(),
            "--quiet".into(),
            path,
        ]);
    }
    None
}

/// ¿Está `name` en el `PATH`?
fn command_exists(name: &str) -> bool {
    Command::new("sh")
        .args(["-c", &format!("command -v {name} >/dev/null 2>&1")])
        .status()
        .is_ok_and(|status| status.success())
}

/// Clave corta (8 hex) derivada de la URL para nombrar la caché.
fn url_key(url: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in url.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")[..8].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_key_is_stable_and_short() {
        let key = url_key("https://example.com/a.mp3");
        assert_eq!(key.len(), 8);
        assert_eq!(key, url_key("https://example.com/a.mp3"));
        assert_ne!(url_key("a"), url_key("b"));
    }

    #[test]
    fn extension_of_parses_url() {
        assert_eq!(extension_of("https://x/y/a.mp3?token=1"), "mp3");
        assert_eq!(extension_of("https://x/y/b.ogg"), "ogg");
        // Sin extensión o extensión inválida → "audio".
        assert_eq!(extension_of("https://x/y/noext"), "audio");
    }
}
