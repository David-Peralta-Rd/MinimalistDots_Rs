//! Subcomando `language`: selector compacto de idioma nativo en GPUI (`LayerShell`).
//!
//! Flota centrado justo encima de Ironbar, guarda la elección en
//! `~/.config/minimalistdots/settings.toml` y los paneles GPUI recargan el nuevo
//! catálogo automáticamente al abrirse.

use std::fs;

use gpui::{
    AppContext, AsyncApp, Bounds, Context, FocusHandle, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ParentElement, Render, ScrollDelta, ScrollEvent,
    StatefulInteractiveElement, Styled, Window, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, div,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point, px, size,
};
use md_core::{LanguageMetrics, ListViewport, available_languages, read_settings_language};

use crate::gpui_theme::GpuiTheme;
use crate::i18n::{Texts, lang_dir, settings_path};
use crate::ui_host::{self, HostState};

/// Punto de entrada de `md language`: alterna el selector compacto en el demonio GPUI.
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    ui_host::trigger_or_spawn("language:toggle", "language")
}

/// Abre la ventana `LayerShell` compacta flotante sobre Ironbar.
pub(crate) async fn open_window(
    cx: &mut AsyncApp,
    state: &HostState,
) -> Option<WindowHandle<LanguageView>> {
    let monitor = ui_host::focused_monitor_geometry();
    let (display_id, screen_w, screen_h) =
        cx.update(|cx| ui_host::resolve_target_display(cx, monitor));
    let metrics = LanguageMetrics::from_screen(screen_w, screen_h);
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
        app_id: Some("md.language".to_owned()),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: "md.language".to_owned(),
            layer: Layer::Overlay,
            anchor: Anchor::BOTTOM,
            exclusive_zone: None,
            exclusive_edge: None,
            margin: Some((px(0.0), px(0.0), px(metrics.bottom_margin), px(0.0))),
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
        }),
        ..Default::default()
    };

    let task = cx.update(|cx| {
        cx.open_window(options, move |window, cx| {
            cx.new(|cx| LanguageView::new(theme, metrics, texts, window, cx))
        })
    });

    task.await.ok()
}

fn current_language_code() -> String {
    fs::read_to_string(settings_path())
        .ok()
        .and_then(|raw| read_settings_language(&raw))
        .unwrap_or_else(|| "es".to_owned())
}

fn filter_languages(languages: &[(String, String)], query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return (0..languages.len()).collect();
    }
    languages
        .iter()
        .enumerate()
        .filter(|(_, (code, name))| {
            code.to_lowercase().contains(&q)
                || name.to_lowercase().contains(&q)
                || md_core::score(&q, name).is_some()
        })
        .map(|(idx, _)| idx)
        .collect()
}

/// Vista compacta del selector de idioma encima de Ironbar.
pub(crate) struct LanguageView {
    languages: Vec<(String, String)>,
    filtered: Vec<usize>,
    current_code: String,
    viewport: ListViewport,
    query: String,
    theme: GpuiTheme,
    metrics: LanguageMetrics,
    texts: Texts,
    focus_handle: FocusHandle,
}

impl LanguageView {
    fn new(
        theme: GpuiTheme,
        metrics: LanguageMetrics,
        texts: Texts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        let languages = available_languages(&lang_dir()).unwrap_or_default();
        let current_code = current_language_code();
        let filtered = filter_languages(&languages, "");
        let mut viewport = ListViewport::new();
        if let Some(pos) = filtered
            .iter()
            .position(|&idx| languages.get(idx).is_some_and(|(c, _)| c == &current_code))
        {
            viewport.select(pos, filtered.len(), metrics.visible_rows);
        }

        Self {
            languages,
            filtered,
            current_code,
            viewport,
            query: String::new(),
            theme,
            metrics,
            texts,
            focus_handle,
        }
    }

    fn refilter(&mut self, cx: &mut Context<Self>) {
        self.filtered = filter_languages(&self.languages, &self.query);
        self.viewport.reset();
        cx.notify();
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self
            .viewport
            .move_selection(delta, self.filtered.len(), self.metrics.visible_rows)
        {
            cx.notify();
        }
    }

    fn choose_index(&mut self, pos: usize, window: &mut Window) {
        let Some(&idx) = self.filtered.get(pos) else {
            return;
        };
        let Some((code, name)) = self.languages.get(idx).cloned() else {
            return;
        };
        let path = settings_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if fs::write(&path, format!("idioma = \"{code}\"\n")).is_ok() {
            std::thread::spawn(move || {
                let updated = Texts::load();
                crate::util::notify_send(
                    &updated.t("escritorio.welcome_idioma"),
                    2500,
                    &updated.t("escritorio.lang_cambiado"),
                    &format!("{name} ({code})"),
                );
            });
        }
        window.remove_window();
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let key = ks.key.as_str();
        let ctrl = ks.modifiers.control;
        let alt = ks.modifiers.alt;
        let platform = ks.modifiers.platform;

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
                .select(0, self.filtered.len(), self.metrics.visible_rows)
            {
                cx.notify();
            }
            return;
        }
        if key.eq_ignore_ascii_case("end") {
            let last = self.filtered.len().saturating_sub(1);
            if self
                .viewport
                .select(last, self.filtered.len(), self.metrics.visible_rows)
            {
                cx.notify();
            }
            return;
        }
        if key.eq_ignore_ascii_case("enter") || key.eq_ignore_ascii_case("return") {
            self.choose_index(self.viewport.selected(), window);
            return;
        }
        if key.eq_ignore_ascii_case("backspace") {
            if ctrl {
                self.query.clear();
            } else {
                self.query.pop();
            }
            self.refilter(cx);
            return;
        }
        if ctrl && key.eq_ignore_ascii_case("u") {
            self.query.clear();
            self.refilter(cx);
            return;
        }
        if ctrl || alt || platform {
            return;
        }
        if key.eq_ignore_ascii_case("space") {
            self.query.push(' ');
            self.refilter(cx);
            return;
        }
        if let Some(text) = ks.key_char.as_deref() {
            let mut changed = false;
            for ch in text.chars() {
                if !ch.is_control() {
                    self.query.push(ch);
                    changed = true;
                }
            }
            if changed {
                self.refilter(cx);
            }
        }
    }

    fn on_scroll(&mut self, event: &ScrollEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let changed = match event.delta {
            ScrollDelta::Lines(p) => {
                self.viewport
                    .scroll_lines(-p.y, self.filtered.len(), self.metrics.visible_rows)
            }
            ScrollDelta::Pixels(p) => self.viewport.scroll_pixels(
                -f32::from(p.y),
                self.metrics.row_height.max(34.0),
                self.filtered.len(),
                self.metrics.visible_rows,
            ),
        };
        if changed {
            cx.notify();
        }
    }
}

impl Render for LanguageView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let m = self.metrics;
        let t = self.theme;
        let total = self.filtered.len();
        let selected = self.viewport.selected();
        let range = self.viewport.visible_range(total, m.visible_rows);

        let search_content = if self.query.is_empty() {
            div()
                .flex()
                .flex_row()
                .items_center()
                .flex_1()
                .min_w_0()
                .gap(px(2.0))
                .child(
                    div()
                        .w(px(1.5))
                        .h(px(m.font_size_normal * 1.1))
                        .bg(t.cursor),
                )
                .child(
                    div()
                        .text_size(px(m.font_size_small))
                        .text_color(t.subtext)
                        .truncate()
                        .child(self.texts.t("escritorio.lang_buscar")),
                )
        } else {
            div()
                .flex()
                .flex_row()
                .items_center()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(m.font_size_small))
                        .text_color(t.text)
                        .truncate()
                        .child(self.query.clone()),
                )
                .child(
                    div()
                        .ml(px(1.0))
                        .w(px(1.5))
                        .h(px(m.font_size_normal * 1.1))
                        .bg(t.cursor),
                )
        };

        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .h(px(m.header_height))
            .px(px(m.inner_pad * 0.9))
            .gap(px(m.row_gap * 1.5))
            .rounded(px(m.radius_control))
            .bg(t.search_bg)
            .border_1()
            .border_color(t.search_border)
            .child(
                div()
                    .text_size(px(m.font_size_normal))
                    .text_color(t.subtext)
                    .child("⌕"),
            )
            .child(search_content);

        let list_h = (m.visible_rows as f32) * m.row_height
            + (m.visible_rows.saturating_sub(1) as f32) * m.row_gap;

        let mut list = div()
            .flex()
            .flex_col()
            .w_full()
            .h(px(list_h))
            .gap(px(m.row_gap));

        if total == 0 {
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size_full()
                    .rounded(px(m.radius_control))
                    .bg(t.slot_idle_bg)
                    .text_size(px(m.font_size_normal))
                    .text_color(t.subtext)
                    .child(self.texts.t("escritorio.lang_vacio")),
            );
        } else {
            for pos in range {
                let Some(&idx) = self.filtered.get(pos) else {
                    continue;
                };
                let Some((code, name)) = self.languages.get(idx) else {
                    continue;
                };
                let is_selected = pos == selected;
                let is_active = code == &self.current_code;

                let mut row = div()
                    .id(("lang-row", idx))
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .h(px(m.row_height))
                    .px(px(m.row_pad + 4.0))
                    .gap(px(m.row_gap * 2.0))
                    .rounded(px(m.radius_control))
                    .border_1()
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
                        if *hovered && view.viewport.hover(pos, view.filtered.len()) {
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |view, _ev, window, _cx| {
                        view.choose_index(pos, window);
                    }))
                    .child(
                        div()
                            .w(px(34.0))
                            .py(px(2.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(m.radius_badge))
                            .bg(t.badge_bg)
                            .text_size(px(m.font_size_small * 0.9))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.badge_text)
                            .whitespace_nowrap()
                            .child(code.to_uppercase()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(m.font_size_normal))
                            .font_weight(if is_active || is_selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(t.text)
                            .truncate()
                            .child(name.clone()),
                    );

                if is_active {
                    row = row.child(
                        div()
                            .px(px(m.row_pad * 1.2))
                            .py(px(2.0))
                            .rounded(px(m.radius_badge))
                            .bg(t.visual_badge_bg)
                            .text_size(px(m.font_size_small * 0.85))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.visual_badge_text)
                            .whitespace_nowrap()
                            .child(self.texts.t("escritorio.wp_activo")),
                    );
                }

                list = list.child(row);
            }
        }

        let footer = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(m.footer_height))
            .px(px(m.row_pad))
            .child(
                div()
                    .text_size(px(m.font_size_small * 0.92))
                    .text_color(t.subtext)
                    .child(self.texts.t("escritorio.welcome_idioma")),
            )
            .child(
                div()
                    .text_size(px(m.font_size_small * 0.9))
                    .text_color(t.subtext)
                    .whitespace_nowrap()
                    .child(self.texts.t("escritorio.lang_ayuda")),
            );

        let inner_card = div()
            .flex()
            .flex_col()
            .size_full()
            .p(px(m.inner_pad))
            .gap(px(m.section_gap))
            .rounded(px(m.radius_inner))
            .bg(t.inner_bg)
            .border_1()
            .border_color(t.inner_border)
            .child(header)
            .child(list)
            .child(footer);

        // Marco exterior concéntrico compacto flotante encima de Ironbar.
        div()
            .id("md-language-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_scroll(cx.listener(Self::on_scroll))
            .on_mouse_down(MouseButton::Right, |_, window, _| {
                window.remove_window();
            })
            .size_full()
            .p(px(m.frame_gap))
            .rounded(px(m.radius_outer))
            .bg(t.outer_bg)
            .border_1()
            .border_color(t.outer_border)
            .child(inner_card)
    }
}
