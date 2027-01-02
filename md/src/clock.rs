//! Subcomando `clock`: reloj de escritorio persistente en GPUI (`Layer::Bottom`).
//!
//! Se ancla en el lado izquierdo (`namespace: "md-clock"`, sin foco de teclado)
//! y se adapta a la luminancia del fondo actual. Mantiene `md clock --color`.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, SystemTime};

use gpui::{
    AppContext, AsyncApp, Bounds, Context, FontWeight, IntoElement, ParentElement, Render, Rgba,
    SharedString, Styled, Window, WindowBackgroundAppearance, WindowBounds, WindowHandle,
    WindowKind, WindowOptions, div,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point, px, size,
};
use md_core::{ClockMetrics, Palette};

use crate::gpui_theme::to_rgba;
use crate::ui_host::{self, HostState};
use crate::util;

/// Ejecuta/alterna el reloj persistente en GPUI (lado izquierdo).
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    ui_host::trigger_or_spawn("clock:toggle", "clock")
}

/// Imprime un color de texto con contraste para el fondo actual (JSON).
pub fn print_color() -> Result<(), Box<dyn std::error::Error>> {
    let palette = util::load_palette();
    let mut text = palette.text.hex();
    if let Some((path, _)) = read_wallpaper_meta()
        && let Some(avg) = wallpaper_luminance(&path)
    {
        text = if avg < 128 {
            palette.contrast_light.hex()
        } else {
            palette.contrast_dark.hex()
        };
    }
    println!("{}", serde_json::json!({ "text": text }));
    Ok(())
}

fn read_wallpaper_meta() -> Option<(PathBuf, Option<SystemTime>)> {
    let home = std::env::var_os("HOME")?;
    let state = PathBuf::from(home).join(".cache/hypr/current_wallpaper");
    let raw = fs::read_to_string(state).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let path = PathBuf::from(trimmed);
    let mtime = fs::metadata(&path).ok().and_then(|m| m.modified().ok());
    Some((path, mtime))
}

fn wallpaper_luminance(path: &PathBuf) -> Option<u64> {
    let img = image::open(path).ok()?;
    let small = img.resize_exact(32, 32, image::imageops::FilterType::Triangle);
    let rgb = small.to_rgb8();
    let mut sum: u64 = 0;
    let mut count: u64 = 0;
    for px in rgb.pixels() {
        let l = (0.299 * px[0] as f64 + 0.587 * px[1] as f64 + 0.114 * px[2] as f64) as u64;
        sum += l;
        count += 1;
    }
    sum.checked_div(count)
}

fn wallpaper_contrast_colors(
    palette: &Palette,
) -> (Rgba, Rgba, Option<(String, Option<SystemTime>)>) {
    if let Some((path, mtime)) = read_wallpaper_meta() {
        let key = Some((path.to_string_lossy().into_owned(), mtime));
        if let Some(avg) = wallpaper_luminance(&path) {
            return if avg < 128 {
                (
                    to_rgba(palette.contrast_light, 0xFF),
                    gpui::rgba(0x00000099),
                    key,
                )
            } else {
                (
                    to_rgba(palette.contrast_dark, 0xFF),
                    gpui::rgba(0xFFFFFF99),
                    key,
                )
            };
        }
        return (to_rgba(palette.text, 0xFF), gpui::rgba(0x00000080), key);
    }
    (to_rgba(palette.text, 0xFF), gpui::rgba(0x00000080), None)
}

fn read_time_and_date() -> (String, String) {
    let output = Command::new("date").arg("+%H:%M\n%a, %d %b").output().ok();
    let Some(output) = output.filter(|o| o.status.success()) else {
        return ("--:--".to_owned(), String::new());
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let mut lines = text.lines();
    let time_str = lines.next().unwrap_or("--:--").trim().to_owned();
    let date_str = lines.next().unwrap_or("").trim().to_lowercase();
    (time_str, date_str)
}

/// Abre la ventana del reloj de escritorio en la capa `Bottom`, lado izquierdo.
pub(crate) async fn open_window(
    cx: &mut AsyncApp,
    _state: &HostState,
) -> Option<WindowHandle<ClockView>> {
    let monitor = ui_host::focused_monitor_geometry();
    let (display_id, screen_w, screen_h) =
        cx.update(|cx| ui_host::resolve_target_display(cx, monitor));
    let metrics = ClockMetrics::from_screen(screen_w, screen_h);

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(px(0.0), px(0.0)),
            size: size(px(metrics.window_width), px(metrics.window_height)),
        })),
        titlebar: None,
        focus: false,
        show: true,
        display_id,
        app_id: Some("md.clock".to_owned()),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: "md-clock".to_owned(),
            layer: Layer::Bottom,
            anchor: Anchor::LEFT | Anchor::TOP,
            exclusive_zone: Some(px(0.0)),
            exclusive_edge: None,
            margin: Some((
                px(metrics.top_margin),
                px(0.0),
                px(0.0),
                px(metrics.left_margin),
            )),
            keyboard_interactivity: KeyboardInteractivity::None,
        }),
        ..Default::default()
    };

    let task = cx.update(|cx| {
        cx.open_window(options, move |_window, cx| {
            cx.new(|cx| ClockView::new(metrics, cx))
        })
    });

    task.await.ok()
}

const PREFERRED_CLOCK_FONTS: &[&str] = &[
    "Noto Sans Mono",
    "Noto Sans Mono Black",
    "JetBrainsMono Nerd Font",
    "JetBrainsMono Nerd Font Mono",
    "JetBrains Mono",
    "DejaVu Sans Mono",
    "Liberation Mono",
];

fn resolve_clock_font(cx: &Context<ClockView>) -> Option<SharedString> {
    let available = cx.text_system().all_font_names();
    PREFERRED_CLOCK_FONTS
        .iter()
        .find(|wanted| available.iter().any(|name| name == *wanted))
        .map(|name| SharedString::from(*name))
}

/// Vista persistente del reloj de escritorio en GPUI.
pub(crate) struct ClockView {
    time_str: String,
    date_str: String,
    text_color: Rgba,
    shadow_color: Rgba,
    font_family: Option<SharedString>,
    last_wallpaper: Option<(String, Option<SystemTime>)>,
    last_palette_mtime: Option<SystemTime>,
    metrics: ClockMetrics,
}

impl ClockView {
    fn new(metrics: ClockMetrics, cx: &mut Context<Self>) -> Self {
        let (time_str, date_str) = read_time_and_date();
        let palette = util::load_palette();
        let last_palette_mtime = util::palette_mtime();
        let (text_color, shadow_color, last_wallpaper) = wallpaper_contrast_colors(&palette);
        let font_family = resolve_clock_font(cx);

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(2)).await;

                let (next_time, next_date) = cx
                    .background_executor()
                    .spawn(async { read_time_and_date() })
                    .await;

                let current_wp =
                    read_wallpaper_meta().map(|(p, m)| (p.to_string_lossy().into_owned(), m));
                let current_pal_mtime = util::palette_mtime();

                let needs_color_refresh = this
                    .read_with(cx, |view, _| {
                        view.last_wallpaper != current_wp
                            || view.last_palette_mtime != current_pal_mtime
                    })
                    .unwrap_or(false);

                let new_colors = if needs_color_refresh {
                    Some(
                        cx.background_executor()
                            .spawn(async move {
                                let palette = util::load_palette();
                                (wallpaper_contrast_colors(&palette), current_pal_mtime)
                            })
                            .await,
                    )
                } else {
                    None
                };

                let alive = this.update(cx, |view, cx| {
                    let mut changed = false;
                    if view.time_str != next_time {
                        view.time_str = next_time;
                        changed = true;
                    }
                    if view.date_str != next_date {
                        view.date_str = next_date;
                        changed = true;
                    }
                    if let Some(((fg, sh, wp_key), pal_mtime)) = new_colors {
                        if view.text_color != fg || view.shadow_color != sh {
                            view.text_color = fg;
                            view.shadow_color = sh;
                            changed = true;
                        }
                        view.last_wallpaper = wp_key;
                        view.last_palette_mtime = pal_mtime;
                    }
                    if changed {
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            time_str,
            date_str,
            text_color,
            shadow_color,
            font_family,
            last_wallpaper,
            last_palette_mtime,
            metrics,
        }
    }

    fn shadowed_text(
        text: String,
        font_family: Option<&SharedString>,
        font_size: f32,
        weight: FontWeight,
        fg: Rgba,
        shadow: Rgba,
    ) -> impl IntoElement {
        let mut el = div()
            .relative()
            .text_size(px(font_size))
            .font_weight(weight)
            .whitespace_nowrap();

        if let Some(family) = font_family {
            el = el.font_family(family.clone());
        }

        el.child(
            div()
                .absolute()
                .top(px(0.0))
                .left(px(-1.5))
                .text_color(shadow)
                .child(text.clone()),
        )
        .child(
            div()
                .absolute()
                .top(px(0.0))
                .left(px(1.5))
                .text_color(shadow)
                .child(text.clone()),
        )
        .child(
            div()
                .absolute()
                .top(px(-1.5))
                .left(px(0.0))
                .text_color(shadow)
                .child(text.clone()),
        )
        .child(
            div()
                .absolute()
                .top(px(1.5))
                .left(px(0.0))
                .text_color(shadow)
                .child(text.clone()),
        )
        .child(div().text_color(fg).child(text))
    }
}

impl Render for ClockView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let m = self.metrics;

        div()
            .flex()
            .flex_col()
            .items_end()
            .justify_center()
            .size_full()
            .pr(px(m.inner_right_pad))
            .gap(px(m.line_gap))
            .child(Self::shadowed_text(
                self.time_str.clone(),
                self.font_family.as_ref(),
                m.font_size_time,
                FontWeight::BLACK,
                self.text_color,
                self.shadow_color,
            ))
            .child(Self::shadowed_text(
                self.date_str.clone(),
                self.font_family.as_ref(),
                m.font_size_date,
                FontWeight::BOLD,
                self.text_color,
                self.shadow_color,
            ))
    }
}
