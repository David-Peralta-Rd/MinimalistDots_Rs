//! Subcomando `welcome`: pantalla de bienvenida centrada en GPUI (`LayerShell`).
//!
//! Organiza en doble marco concéntrico adaptativo:
//! - Cabecera hero con título, subtítulo, versión y cierre.
//! - Columna izquierda con accesos rápidos (idioma, atajos, fondos, GitHub) y
//!   selector persistente para mostrar u ocultar la bienvenida al iniciar sesión.
//! - Columna derecha con novedades (`updates.toml`) navegables con teclado y
//!   rueda del ratón usando `ListViewport` desacoplado del hover.

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use gpui::{
    AppContext, AsyncApp, Bounds, Context, FocusHandle, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ParentElement, Render, ScrollDelta, ScrollEvent,
    StatefulInteractiveElement, Styled, Window, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, div,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point, px, size,
};
use md_core::{ListViewport, Update, WelcomeMetrics, load_updates};

use crate::gpui_theme::GpuiTheme;
use crate::i18n::{Texts, minimalistdots_dir, settings_path};
use crate::ui_host::{self, HostState};

const GITHUB_URL: &str = "https://github.com/David-Peralta-Rd/MinimalistDots_Rs";

fn read_bool(key: &str, default: bool) -> bool {
    let text = fs::read_to_string(settings_path()).unwrap_or_default();
    for line in text.lines() {
        let line = line.trim();
        if let Some((k, v)) = line.split_once('=')
            && k.trim() == key
        {
            return v.trim().trim_matches('"') == "true";
        }
    }
    default
}

fn write_bool(key: &str, value: bool) {
    let path = settings_path();
    let mut lines: Vec<String> = fs::read_to_string(&path)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect();
    let mut found = false;
    for line in &mut lines {
        if line.split_once('=').is_some_and(|(k, _)| k.trim() == key) {
            *line = format!("{key} = {}", if value { "true" } else { "false" });
            found = true;
        }
    }
    if !found {
        lines.push(format!("{key} = {}", if value { "true" } else { "false" }));
    }
    let _ = fs::create_dir_all(path.parent().unwrap_or_else(|| Path::new(".")));
    let _ = fs::write(&path, lines.join("\n") + "\n");
}

/// Punto de entrada de `md welcome`.
pub fn run(toggle: bool) -> Result<(), Box<dyn std::error::Error>> {
    if toggle {
        let new_val = !read_bool("bienvenida", true);
        write_bool("bienvenida", new_val);
        return Ok(());
    }

    if !read_bool("bienvenida", true) {
        return Ok(());
    }

    ui_host::trigger_or_spawn("welcome:toggle", "welcome")
}

/// Abre la ventana centrada de bienvenida en el monitor enfocado.
pub(crate) async fn open_window(
    cx: &mut AsyncApp,
    state: &HostState,
) -> Option<WindowHandle<WelcomeView>> {
    let monitor = ui_host::focused_monitor_geometry();
    let (display_id, screen_w, screen_h) =
        cx.update(|cx| ui_host::resolve_target_display(cx, monitor));
    let metrics = WelcomeMetrics::from_screen(screen_w, screen_h);
    let theme = state.theme;
    let texts = state.texts.clone();

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(px(0.0), px(0.0)),
            size: size(px(metrics.window_width), px(metrics.window_height)),
        })),
        titlebar: None,
        focus: true,
        show: true,
        display_id,
        app_id: Some("md.welcome".to_owned()),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: "md.welcome".to_owned(),
            layer: Layer::Overlay,
            anchor: Anchor::empty(),
            exclusive_zone: None,
            exclusive_edge: None,
            margin: None,
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
        }),
        ..Default::default()
    };

    let task = cx.update(|cx| {
        cx.open_window(options, move |window, cx| {
            cx.new(|cx| WelcomeView::new(theme, metrics, texts, window, cx))
        })
    });

    task.await.ok()
}

/// Vista principal de la pantalla de bienvenida nativa en GPUI.
pub(crate) struct WelcomeView {
    updates: Vec<Update>,
    viewport: ListViewport,
    bienvenida_on: bool,
    theme: GpuiTheme,
    metrics: WelcomeMetrics,
    texts: Texts,
    focus_handle: FocusHandle,
}

impl WelcomeView {
    fn new(
        theme: GpuiTheme,
        metrics: WelcomeMetrics,
        texts: Texts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        let updates = load_updates(&minimalistdots_dir().join("updates.toml"));
        let bienvenida_on = read_bool("bienvenida", true);

        Self {
            updates,
            viewport: ListViewport::new(),
            bienvenida_on,
            theme,
            metrics,
            texts,
            focus_handle,
        }
    }

    fn toggle_startup(&mut self, cx: &mut Context<Self>) {
        self.bienvenida_on = !self.bienvenida_on;
        write_bool("bienvenida", self.bienvenida_on);
        cx.notify();
    }

    fn trigger_panel(cmd: &'static str, panel: &'static str) {
        std::thread::spawn(move || {
            let _ = ui_host::trigger_or_spawn(cmd, panel);
        });
    }

    fn open_github() {
        let _ = Command::new("xdg-open")
            .arg(GITHUB_URL)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self
            .viewport
            .move_selection(delta, self.updates.len(), self.metrics.visible_cards)
        {
            cx.notify();
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if key.eq_ignore_ascii_case("escape") {
            window.remove_window();
            return;
        }
        if key.eq_ignore_ascii_case("up") {
            self.move_selection(-1, cx);
            return;
        }
        if key.eq_ignore_ascii_case("down") {
            self.move_selection(1, cx);
            return;
        }
        if key.eq_ignore_ascii_case("home") {
            if self
                .viewport
                .select(0, self.updates.len(), self.metrics.visible_cards)
            {
                cx.notify();
            }
            return;
        }
        if key.eq_ignore_ascii_case("end") {
            let last = self.updates.len().saturating_sub(1);
            if self
                .viewport
                .select(last, self.updates.len(), self.metrics.visible_cards)
            {
                cx.notify();
            }
        }
    }

    fn on_scroll(&mut self, event: &ScrollEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let step_px = (self.metrics.update_card_height + self.metrics.row_gap).max(40.0);
        let changed = match event.delta {
            ScrollDelta::Lines(p) => {
                self.viewport
                    .scroll_lines(-p.y, self.updates.len(), self.metrics.visible_cards)
            }
            ScrollDelta::Pixels(p) => self.viewport.scroll_pixels(
                -f32::from(p.y),
                step_px,
                self.updates.len(),
                self.metrics.visible_cards,
            ),
        };
        if changed {
            cx.notify();
        }
    }

    fn action_card(
        &self,
        id: &'static str,
        icon: &'static str,
        label: String,
        desc: String,
        on_click: impl Fn(&mut Self, &gpui::ClickEvent, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let m = self.metrics;
        let t = self.theme;
        let icon_size = (m.action_card_height - 2.0 * (m.card_pad + m.control_border)).max(24.0);

        div()
            .id(id)
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .h(px(m.action_card_height))
            .p(px(m.card_pad))
            .gap(px(m.row_gap * 1.4))
            .rounded(px(m.radius_control))
            .border_1()
            .bg(t.slot_idle_bg)
            .border_color(t.slot_idle_border)
            .hover(move |s| s.bg(t.slot_hover_bg).border_color(t.slot_hover_border))
            .on_click(cx.listener(on_click))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(icon_size))
                    .h(px(icon_size))
                    .flex_shrink_0()
                    .rounded(px(m.radius_badge))
                    .bg(t.badge_bg)
                    .text_size(px(m.font_size_section))
                    .text_color(t.badge_text)
                    .child(icon),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .gap(px(2.0))
                    .child(
                        div()
                            .w_full()
                            .text_size(px(m.font_size_normal))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text)
                            .truncate()
                            .child(label),
                    )
                    .child(
                        div()
                            .w_full()
                            .text_size(px(m.font_size_small))
                            .text_color(t.subtext)
                            .truncate()
                            .child(desc),
                    ),
            )
    }
}

impl Render for WelcomeView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let m = self.metrics;
        let t = self.theme;
        let total = self.updates.len();
        let selected = self.viewport.selected();
        let offset = self.viewport.offset();
        let range = self.viewport.visible_range(total, m.visible_cards);

        let hero = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(m.hero_height))
            .px(px(m.card_pad * 2.2))
            .py(px(m.card_pad))
            .gap(px(m.section_gap))
            .rounded(px(m.radius_control))
            .border_1()
            .bg(t.search_bg)
            .border_color(t.slot_idle_border)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .gap(px(2.0))
                    .child(
                        div()
                            .w_full()
                            .text_size(px(m.font_size_title))
                            .font_weight(FontWeight::EXTRA_BOLD)
                            .text_color(t.text)
                            .truncate()
                            .child(self.texts.t("escritorio.welcome_titulo")),
                    )
                    .child(
                        div()
                            .w_full()
                            .text_size(px(m.font_size_small))
                            .text_color(t.subtext)
                            .truncate()
                            .child(self.texts.t("escritorio.welcome_subtitulo")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_shrink_0()
                    .gap(px(m.row_gap))
                    .child(
                        div()
                            .px(px(m.card_pad * 1.4))
                            .py(px(m.card_pad * 0.6))
                            .rounded(px(m.radius_badge))
                            .bg(t.visual_badge_bg)
                            .border_1()
                            .border_color(t.slot_idle_border)
                            .text_size(px(m.font_size_small))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.visual_badge_text)
                            .whitespace_nowrap()
                            .child(format!("v{}", env!("CARGO_PKG_VERSION"))),
                    )
                    .child(
                        div()
                            .id("welcome-close-top")
                            .flex()
                            .items_center()
                            .justify_center()
                            .w(px((m.hero_height * 0.50).round().clamp(28.0, 40.0)))
                            .h(px((m.hero_height * 0.50).round().clamp(28.0, 40.0)))
                            .rounded(px(m.radius_badge))
                            .border_1()
                            .bg(t.slot_idle_bg)
                            .border_color(t.slot_idle_border)
                            .text_size(px(m.font_size_normal))
                            .text_color(t.text)
                            .hover(move |s| {
                                s.bg(t.danger_hover_bg)
                                    .border_color(t.danger_border)
                                    .text_color(t.danger_text)
                            })
                            .on_click(cx.listener(|_view, _ev, window, _cx| {
                                window.remove_window();
                            }))
                            .child("✕"),
                    ),
            );

        let startup_badge_label = if self.bienvenida_on {
            self.texts.t("escritorio.welcome_inicio_on")
        } else {
            self.texts.t("escritorio.welcome_inicio_off")
        };

        let startup_toggle = div()
            .id("welcome-startup-toggle")
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(m.action_card_height))
            .px(px(m.card_pad * 1.6))
            .py(px(m.card_pad))
            .gap(px(m.row_gap))
            .rounded(px(m.radius_control))
            .border_1()
            .bg(t.slot_idle_bg)
            .border_color(t.slot_idle_border)
            .hover(move |s| s.bg(t.slot_hover_bg).border_color(t.slot_hover_border))
            .on_click(cx.listener(|view, _ev, _win, cx| {
                view.toggle_startup(cx);
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(m.font_size_normal))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(t.text)
                    .truncate()
                    .child(self.texts.t("escritorio.welcome_inicio_titulo")),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .px(px(m.card_pad * 1.3))
                    .py(px(m.card_pad * 0.55))
                    .rounded(px(m.radius_badge))
                    .border_1()
                    .bg(if self.bienvenida_on {
                        t.visual_badge_bg
                    } else {
                        t.danger_bg
                    })
                    .border_color(if self.bienvenida_on {
                        t.slot_hover_border
                    } else {
                        t.danger_border
                    })
                    .text_size(px(m.font_size_small))
                    .font_weight(FontWeight::BOLD)
                    .text_color(if self.bienvenida_on {
                        t.visual_badge_text
                    } else {
                        t.danger_text
                    })
                    .whitespace_nowrap()
                    .child(startup_badge_label),
            );

        let sidebar = div()
            .flex()
            .flex_col()
            .w(px(m.sidebar_width))
            .h_full()
            .flex_shrink_0()
            .min_w_0()
            .gap(px(m.row_gap))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .h(px(m.section_header_height))
                    .px(px(m.card_pad * 0.6))
                    .text_size(px(m.font_size_section))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text)
                    .truncate()
                    .child(format!("⚡ {}", self.texts.t("escritorio.welcome_accesos"))),
            )
            .child(self.action_card(
                "welcome-act-lang",
                "🌐",
                self.texts.t("escritorio.welcome_idioma"),
                self.texts.t("escritorio.welcome_idioma_desc"),
                |_view, _ev, _win, _cx| Self::trigger_panel("language:open", "language"),
                cx,
            ))
            .child(self.action_card(
                "welcome-act-binds",
                "⌨️",
                self.texts.t("escritorio.welcome_atajos"),
                self.texts.t("escritorio.welcome_atajos_desc"),
                |_view, _ev, _win, _cx| Self::trigger_panel("binds:open", "binds"),
                cx,
            ))
            .child(self.action_card(
                "welcome-act-wallpaper",
                "🖼️",
                self.texts.t("escritorio.fondo_pantalla"),
                self.texts.t("escritorio.welcome_fondos_desc"),
                |_view, _ev, _win, _cx| Self::trigger_panel("wallpaper:open", "wallpaper"),
                cx,
            ))
            .child(self.action_card(
                "welcome-act-github",
                "🐙",
                self.texts.t("escritorio.welcome_github"),
                self.texts.t("escritorio.welcome_github_desc"),
                |_view, _ev, _win, _cx| Self::open_github(),
                cx,
            ))
            .child(startup_toggle);

        let updates_header = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(m.section_header_height))
            .px(px(m.card_pad * 0.6))
            .gap(px(m.row_gap))
            .child(
                div()
                    .min_w_0()
                    .text_size(px(m.font_size_section))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text)
                    .truncate()
                    .child(format!(
                        "📦 {}",
                        self.texts.t("escritorio.welcome_novedades")
                    )),
            )
            .child(if total > 0 {
                div()
                    .flex_shrink_0()
                    .px(px(m.card_pad * 1.2))
                    .py(px(m.card_pad * 0.4))
                    .rounded(px(m.radius_badge))
                    .bg(t.badge_bg)
                    .text_size(px(m.font_size_small))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(t.badge_text)
                    .whitespace_nowrap()
                    .child(format!("{} / {}", selected + 1, total))
            } else {
                div()
            });

        let mut cards = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h(px(m.list_height))
            .overflow_hidden()
            .gap(px(m.row_gap));

        if total == 0 {
            cards = cards.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size_full()
                    .p(px(m.card_pad * 2.0))
                    .rounded(px(m.radius_control))
                    .border_1()
                    .bg(t.slot_idle_bg)
                    .border_color(t.slot_idle_border)
                    .text_size(px(m.font_size_normal))
                    .text_color(t.subtext)
                    .child(self.texts.t("escritorio.welcome_sin_novedades")),
            );
        } else {
            for pos in range {
                let Some(update) = self.updates.get(pos) else {
                    continue;
                };
                let is_selected = pos == selected;
                let badge = format!("{:02}", pos + 1);

                let card = div()
                    .id(("welcome-update-card", pos))
                    .flex()
                    .flex_col()
                    .w_full()
                    .h(px(m.update_card_height))
                    .flex_shrink_0()
                    .p(px(m.card_pad * 1.4))
                    .gap(px(m.card_pad * 0.8))
                    .rounded(px(m.radius_control))
                    .border_1()
                    .overflow_hidden()
                    .bg(if is_selected {
                        t.slot_active_bg
                    } else {
                        t.slot_idle_bg
                    })
                    .border_color(if is_selected {
                        t.slot_active_border
                    } else {
                        t.slot_idle_border
                    })
                    .hover(move |s| {
                        s.bg(if is_selected {
                            t.slot_active_bg
                        } else {
                            t.slot_hover_bg
                        })
                        .border_color(if is_selected {
                            t.slot_active_border
                        } else {
                            t.slot_hover_border
                        })
                    })
                    .on_hover(cx.listener(move |view, hovered: &bool, _win, cx| {
                        if *hovered && view.viewport.hover(pos, view.updates.len()) {
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .w_full()
                            .min_w_0()
                            .gap(px(m.row_gap))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .px(px(m.card_pad * 1.1))
                                    .py(px(m.card_pad * 0.35))
                                    .rounded(px(m.radius_badge))
                                    .bg(t.badge_bg)
                                    .text_size(px(m.font_size_small))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.badge_text)
                                    .whitespace_nowrap()
                                    .child(badge),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(m.font_size_normal))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text)
                                    .truncate()
                                    .child(update.titulo.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .w_full()
                            .min_w_0()
                            .overflow_hidden()
                            .text_size(px(m.font_size_small))
                            .text_color(t.subtext)
                            .child(update.descripcion.clone()),
                    );

                cards = cards.child(card);
            }
        }

        let mut updates_area = div()
            .flex()
            .flex_row()
            .w_full()
            .h(px(m.list_height))
            .min_w_0()
            .overflow_hidden()
            .gap(px(m.row_gap))
            .child(cards);

        if total > m.visible_cards {
            let max_offset = (total - m.visible_cards) as f32;
            let track_h = m.list_height;
            let thumb_h = ((m.visible_cards as f32 / total as f32) * track_h)
                .round()
                .clamp(28.0, track_h);
            let max_top = (track_h - thumb_h).max(0.0);
            let thumb_top = (offset as f32 / max_offset).clamp(0.0, 1.0) * max_top;

            updates_area = updates_area.child(
                div()
                    .relative()
                    .w(px(4.0))
                    .h(px(track_h))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(t.slot_idle_bg)
                    .child(
                        div()
                            .absolute()
                            .top(px(thumb_top))
                            .left(px(0.0))
                            .w(px(4.0))
                            .h(px(thumb_h))
                            .rounded_full()
                            .bg(t.search_border),
                    ),
            );
        }

        let updates_col = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .gap(px(m.row_gap))
            .child(updates_header)
            .child(updates_area);

        let body = div()
            .flex()
            .flex_row()
            .w_full()
            .h(px(m.body_height))
            .min_w_0()
            .overflow_hidden()
            .gap(px(m.section_gap))
            .child(sidebar)
            .child(updates_col);

        let footer = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(m.footer_height))
            .gap(px(m.section_gap))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .px(px(m.card_pad * 0.6))
                    .text_size(px(m.font_size_small))
                    .text_color(t.subtext)
                    .truncate()
                    .child(self.texts.t("escritorio.welcome_ayuda")),
            )
            .child(
                div()
                    .id("welcome-exit-btn")
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .h_full()
                    .px(px(m.card_pad * 2.2))
                    .rounded(px(m.radius_control))
                    .border_1()
                    .bg(t.slot_idle_bg)
                    .border_color(t.slot_idle_border)
                    .text_size(px(m.font_size_normal))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(t.text)
                    .hover(move |s| {
                        s.bg(t.danger_hover_bg)
                            .border_color(t.danger_border)
                            .text_color(t.danger_text)
                    })
                    .on_click(cx.listener(|_view, _ev, window, _cx| {
                        window.remove_window();
                    }))
                    .whitespace_nowrap()
                    .child(format!("🚪 {}", self.texts.t("escritorio.welcome_salir"))),
            );

        let inner_card = div()
            .flex()
            .flex_col()
            .size_full()
            .min_w_0()
            .overflow_hidden()
            .p(px(m.inner_pad))
            .gap(px(m.section_gap))
            .rounded(px(m.radius_inner))
            .border_1()
            .bg(t.inner_bg)
            .border_color(t.inner_border)
            .child(hero)
            .child(body)
            .child(footer);

        div()
            .id("welcome-outer-frame")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_scroll(cx.listener(Self::on_scroll))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|_view, _ev, window, _cx| {
                    window.remove_window();
                }),
            )
            .flex()
            .size_full()
            .p(px(m.frame_gap))
            .rounded(px(m.radius_outer))
            .border_1()
            .bg(t.outer_bg)
            .border_color(t.outer_border)
            .child(inner_card)
    }
}
