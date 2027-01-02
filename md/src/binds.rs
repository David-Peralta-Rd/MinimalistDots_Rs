//! Subcomando `binds`: visor de atajos de teclado nativo en GPUI (`LayerShell`).
//!
//! Flota centrado justo encima de Ironbar, lee `~/.cache/hypr/keybinds.json`,
//! permite buscar y filtrar por categoría, y copiar cualquier combinación con
//! Enter o clic.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui::{
    AppContext, AsyncApp, Bounds, Context, FocusHandle, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ParentElement, Render, ScrollDelta, ScrollEvent,
    StatefulInteractiveElement, Styled, Window, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, div,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point, px, size,
};
use md_core::{
    BindsMetrics, Keybind, ListViewport, filter_keybinds, format_combo, keybind_categories,
    parse_keybinds,
};

use crate::gpui_theme::GpuiTheme;
use crate::i18n::Texts;
use crate::ui_host::{self, HostState};

/// Punto de entrada de `md binds`: alterna el visor de atajos en el demonio GPUI.
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    ui_host::trigger_or_spawn("binds:toggle", "binds")
}

/// Ruta del archivo de atajos generado por `export_keybinds.lua`.
fn keybinds_path() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache/hypr/keybinds.json"))
}

fn load_keybinds() -> Vec<Keybind> {
    let Some(path) = keybinds_path() else {
        return Vec::new();
    };
    let Ok(json) = fs::read_to_string(path) else {
        return Vec::new();
    };
    parse_keybinds(&json).unwrap_or_default()
}

/// Abre la ventana `LayerShell` flotante sobre Ironbar.
pub(crate) async fn open_window(
    cx: &mut AsyncApp,
    state: &HostState,
) -> Option<WindowHandle<BindsView>> {
    let monitor = ui_host::focused_monitor_geometry();
    let (display_id, screen_w, screen_h) =
        cx.update(|cx| ui_host::resolve_target_display(cx, monitor));
    let metrics = BindsMetrics::from_screen(screen_w, screen_h);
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
        app_id: Some("md.binds".to_owned()),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: "md.binds".to_owned(),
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
            cx.new(|cx| BindsView::new(theme, metrics, texts, window, cx))
        })
    });

    task.await.ok()
}

/// Vista principal del visor de atajos flotante encima de Ironbar.
pub(crate) struct BindsView {
    keybinds: Vec<Keybind>,
    categories: Vec<String>,
    selected_category: Option<String>,
    filtered: Vec<usize>,
    viewport: ListViewport,
    query: String,
    status_msg: Option<(String, bool, Instant)>,
    theme: GpuiTheme,
    metrics: BindsMetrics,
    texts: Texts,
    focus_handle: FocusHandle,
}

impl BindsView {
    fn new(
        theme: GpuiTheme,
        metrics: BindsMetrics,
        texts: Texts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        let keybinds = load_keybinds();
        let categories = keybind_categories(&keybinds);
        let filtered = filter_keybinds(&keybinds, None, "");

        Self {
            keybinds,
            categories,
            selected_category: None,
            filtered,
            viewport: ListViewport::new(),
            query: String::new(),
            status_msg: None,
            theme,
            metrics,
            texts,
            focus_handle,
        }
    }

    fn refilter(&mut self, cx: &mut Context<Self>) {
        self.filtered = filter_keybinds(
            &self.keybinds,
            self.selected_category.as_deref(),
            &self.query,
        );
        self.viewport.reset();
        cx.notify();
    }

    fn set_category(&mut self, cat: Option<String>, cx: &mut Context<Self>) {
        if self.selected_category != cat {
            self.selected_category = cat;
            self.refilter(cx);
        }
    }

    fn cycle_category(&mut self, forward: bool, cx: &mut Context<Self>) {
        if self.categories.is_empty() {
            return;
        }
        let total = self.categories.len() + 1;
        let current = match &self.selected_category {
            None => 0,
            Some(name) => self
                .categories
                .iter()
                .position(|c| c == name)
                .map(|i| i + 1)
                .unwrap_or(0),
        };
        let next = if forward {
            (current + 1) % total
        } else if current == 0 {
            total - 1
        } else {
            current - 1
        };
        let target = if next == 0 {
            None
        } else {
            self.categories.get(next - 1).cloned()
        };
        self.set_category(target, cx);
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self
            .viewport
            .move_selection(delta, self.filtered.len(), self.metrics.visible_rows)
        {
            cx.notify();
        }
    }

    fn copy_index(&mut self, pos: usize, cx: &mut Context<Self>) {
        let Some(&idx) = self.filtered.get(pos) else {
            return;
        };
        let Some(kb) = self.keybinds.get(idx) else {
            return;
        };
        let combo = format_combo(kb);
        let ok = crate::util::copy_to_clipboard(&combo).is_ok();
        let msg = if ok {
            self.texts.t("escritorio.copiado_portapapeles")
        } else {
            "Error".to_owned()
        };
        self.status_msg = Some((msg, ok, Instant::now()));
        cx.notify();
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let key = ks.key.as_str();
        let ctrl = ks.modifiers.control;
        let alt = ks.modifiers.alt;
        let platform = ks.modifiers.platform;
        let shift = ks.modifiers.shift;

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
        if key.eq_ignore_ascii_case("tab") {
            self.cycle_category(!shift, cx);
            return;
        }
        if key.eq_ignore_ascii_case("enter") || key.eq_ignore_ascii_case("return") {
            self.copy_index(self.viewport.selected(), cx);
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
        if ctrl && key.eq_ignore_ascii_case("v") {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                let single: String = text.chars().filter(|&c| c != '\n' && c != '\r').collect();
                if !single.is_empty() {
                    self.query.push_str(&single);
                    self.refilter(cx);
                }
            }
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
                self.metrics.row_height.max(36.0),
                self.filtered.len(),
                self.metrics.visible_rows,
            ),
        };
        if changed {
            cx.notify();
        }
    }
}

impl Render for BindsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let m = self.metrics;
        let t = self.theme;
        let total = self.filtered.len();
        let selected = self.viewport.selected();
        let range = self.viewport.visible_range(total, m.visible_rows);

        let counter = if total == 0 {
            "0/0".to_owned()
        } else {
            format!("{}/{}", selected + 1, total)
        };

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
                        .child(self.texts.t("escritorio.binds_buscar")),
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

        let search_bar = div()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .h(px(m.search_height))
            .px(px(m.inner_pad))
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
            .child(search_content)
            .child(
                div()
                    .text_size(px(m.font_size_small * 0.92))
                    .text_color(t.subtext)
                    .whitespace_nowrap()
                    .child(counter),
            );

        let mut tabs = div()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .h(px(m.tabs_height))
            .gap(px(m.row_gap * 1.2));

        let all_active = self.selected_category.is_none();
        tabs = tabs.child(
            div()
                .id("binds-cat-all")
                .h_full()
                .px(px(m.inner_pad * 0.75))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(m.radius_control))
                .border_1()
                .bg(if all_active {
                    t.slot_active_bg
                } else {
                    t.slot_idle_bg
                })
                .border_color(if all_active {
                    t.slot_active_border
                } else {
                    t.slot_idle_border
                })
                .text_size(px(m.font_size_small * 0.92))
                .font_weight(if all_active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(if all_active { t.text } else { t.subtext })
                .whitespace_nowrap()
                .hover(move |s| s.bg(t.slot_hover_bg).border_color(t.slot_hover_border))
                .on_click(cx.listener(|view, _ev, _win, cx| {
                    view.set_category(None, cx);
                }))
                .child(self.texts.t("escritorio.binds_todas")),
        );

        for (i, cat) in self.categories.iter().cloned().enumerate() {
            let active = self.selected_category.as_deref() == Some(cat.as_str());
            let label = cat.clone();
            tabs = tabs.child(
                div()
                    .id(("binds-cat", i))
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .px(px(m.row_pad * 1.4))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(m.radius_control))
                    .border_1()
                    .bg(if active {
                        t.slot_active_bg
                    } else {
                        t.slot_idle_bg
                    })
                    .border_color(if active {
                        t.slot_active_border
                    } else {
                        t.slot_idle_border
                    })
                    .text_size(px(m.font_size_small * 0.9))
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(if active { t.text } else { t.subtext })
                    .truncate()
                    .hover(move |s| s.bg(t.slot_hover_bg).border_color(t.slot_hover_border))
                    .on_click(cx.listener(move |view, _ev, _win, cx| {
                        view.set_category(Some(cat.clone()), cx);
                    }))
                    .child(label),
            );
        }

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
                    .child(self.texts.t("escritorio.binds_vacio")),
            );
        } else {
            for pos in range {
                let Some(&idx) = self.filtered.get(pos) else {
                    continue;
                };
                let Some(kb) = self.keybinds.get(idx) else {
                    continue;
                };
                let is_selected = pos == selected;
                let combo = format_combo(kb);

                let row = div()
                    .id(("bind-row", idx))
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .h(px(m.row_height))
                    .px(px(m.row_pad + 4.0))
                    .gap(px(m.row_gap * 2.2))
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
                    .on_click(cx.listener(move |view, _ev, _win, cx| {
                        view.copy_index(pos, cx);
                    }))
                    .child(
                        div()
                            .px(px(m.row_pad * 1.6))
                            .py(px(m.row_pad * 0.55))
                            .rounded(px(m.radius_badge))
                            .bg(t.visual_badge_bg)
                            .border_1()
                            .border_color(t.slot_idle_border)
                            .text_size(px(m.font_size_small * 0.92))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.visual_badge_text)
                            .whitespace_nowrap()
                            .child(combo),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(m.font_size_normal))
                            .font_weight(if is_selected {
                                FontWeight::MEDIUM
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(t.text)
                            .truncate()
                            .child(kb.description.clone()),
                    )
                    .child(
                        div()
                            .px(px(m.row_pad * 1.2))
                            .py(px(m.row_pad * 0.35))
                            .rounded(px(m.radius_badge))
                            .bg(t.bg_badge_bg)
                            .text_size(px(m.font_size_small * 0.85))
                            .text_color(t.bg_badge_text)
                            .whitespace_nowrap()
                            .child(kb.category.clone()),
                    );

                list = list.child(row);
            }
        }

        let footer_left = if let Some((msg, ok, at)) = &self.status_msg
            && at.elapsed() <= Duration::from_secs(3)
        {
            div()
                .text_size(px(m.font_size_small))
                .text_color(if *ok { t.cpu_text } else { t.danger_text })
                .truncate()
                .child(msg.clone())
        } else {
            div()
                .text_size(px(m.font_size_small))
                .text_color(t.subtext)
                .truncate()
                .child(
                    self.texts
                        .t_fill("escritorio.binds_total", &[("total", &total.to_string())]),
                )
        };

        let footer = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(m.footer_height))
            .px(px(m.row_pad))
            .gap(px(m.row_gap * 2.0))
            .child(footer_left)
            .child(
                div()
                    .text_size(px(m.font_size_small * 0.92))
                    .text_color(t.subtext)
                    .whitespace_nowrap()
                    .child(self.texts.t("escritorio.binds_ayuda")),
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
            .child(search_bar)
            .child(tabs)
            .child(list)
            .child(footer);

        // Marco exterior concéntrico flotante encima de Ironbar.
        div()
            .id("md-binds-root")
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
