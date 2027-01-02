//! Subcomando `clip`: historial de `cliphist` nativo en GPUI (`Super + V`).
//!
//! Se posiciona flotando justo encima de Ironbar con el mismo estilo visual
//! que el gestor de tareas: búsqueda difusa, filtro Todo/Texto/Imágenes,
//! miniaturas en caché para capturas y borrado individual o masivo.

use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use gpui::{
    AppContext, AsyncApp, Bounds, Context, FocusHandle, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ObjectFit, ParentElement, Render, ScrollDelta,
    ScrollEvent, StatefulInteractiveElement, Styled, StyledImage, Window,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, div, img,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point, px, size,
};
use md_core::{
    ClipFilter, ClipItem, ClipKind, ListViewport, ProcessMetrics, classify_clip_entry,
    filter_clip_items, parse_clip_list,
};

use crate::gpui_theme::GpuiTheme;
use crate::i18n::Texts;
use crate::ui_host::{self, HostState};

/// Ejecuta el historial de portapapeles en el demonio residente GPUI.
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    ui_host::trigger_or_spawn("clip:toggle", "clip")
}

/// Abre la ventana `LayerShell` flotante sobre Ironbar.
pub(crate) async fn open_window(
    cx: &mut AsyncApp,
    state: &HostState,
) -> Option<WindowHandle<ClipView>> {
    let monitor = ui_host::focused_monitor_geometry();
    let (display_id, screen_w, screen_h) =
        cx.update(|cx| ui_host::resolve_target_display(cx, monitor));
    let metrics = ProcessMetrics::from_screen(screen_w, screen_h);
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
        app_id: Some("md.clip".to_owned()),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: "md.clip".to_owned(),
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
            cx.new(|cx| ClipView::new(theme, metrics, texts, window, cx))
        })
    });

    task.await.ok()
}

/// Vista principal del historial de portapapeles sobre Ironbar.
pub(crate) struct ClipView {
    items: Vec<ClipItem>,
    filtered: Vec<usize>,
    filter: ClipFilter,
    query: String,
    viewport: ListViewport,
    pending_thumbs: HashSet<String>,
    confirm_wipe: Option<Instant>,
    status_msg: Option<(String, bool, Instant)>,
    theme: GpuiTheme,
    metrics: ProcessMetrics,
    texts: Texts,
    focus_handle: FocusHandle,
}

impl ClipView {
    fn new(
        theme: GpuiTheme,
        metrics: ProcessMetrics,
        texts: Texts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        let items = load_items();
        let filtered = filter_clip_items(&items, ClipFilter::All, "");

        let mut view = Self {
            items,
            filtered,
            filter: ClipFilter::All,
            query: String::new(),
            viewport: ListViewport::new(),
            pending_thumbs: HashSet::new(),
            confirm_wipe: None,
            status_msg: None,
            theme,
            metrics,
            texts,
            focus_handle,
        };
        view.ensure_visible_thumbs(cx);
        view
    }

    fn ensure_visible_thumbs(&mut self, cx: &mut Context<Self>) {
        let range = self
            .viewport
            .visible_range(self.filtered.len(), self.metrics.visible_rows);
        for pos in range {
            let Some(&idx) = self.filtered.get(pos) else {
                continue;
            };
            let Some(item) = self.items.get(idx) else {
                continue;
            };
            if item.kind != ClipKind::Image || item.id.is_empty() {
                continue;
            }
            let path = thumb_path(&item.id);
            if path.is_file() || self.pending_thumbs.contains(&item.id) {
                continue;
            }
            let line = item.line.clone();
            let id = item.id.clone();
            self.pending_thumbs.insert(id.clone());

            cx.spawn(async move |this, cx| {
                let done = cx
                    .background_executor()
                    .spawn(async move { generate_thumb(&line, &path) })
                    .await;
                let _ = this.update(cx, |view, cx| {
                    view.pending_thumbs.remove(&id);
                    if done {
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    fn refilter(&mut self, cx: &mut Context<Self>) {
        self.filtered = filter_clip_items(&self.items, self.filter, &self.query);
        self.viewport.reset();
        self.ensure_visible_thumbs(cx);
        cx.notify();
    }

    fn set_filter(&mut self, filter: ClipFilter, cx: &mut Context<Self>) {
        if self.filter != filter {
            self.filter = filter;
            self.refilter(cx);
        }
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self
            .viewport
            .move_selection(delta, self.filtered.len(), self.metrics.visible_rows)
        {
            self.ensure_visible_thumbs(cx);
            cx.notify();
        }
    }

    fn copy_index(&mut self, pos: usize, window: &mut Window) {
        let Some(&idx) = self.filtered.get(pos) else {
            return;
        };
        let Some(item) = self.items.get(idx) else {
            return;
        };
        let _ = copy(&item.line);
        window.remove_window();
    }

    fn delete_item_at(&mut self, idx: usize, cx: &mut Context<Self>) {
        let Some(item) = self.items.get(idx) else {
            return;
        };
        let line = item.line.clone();
        let id = item.id.clone();
        if delete(&line).is_ok() {
            if !id.is_empty() {
                let _ = fs::remove_file(thumb_path(&id));
            }
            self.items.remove(idx);
            self.filtered = filter_clip_items(&self.items, self.filter, &self.query);
            self.viewport
                .clamp(self.filtered.len(), self.metrics.visible_rows);
            self.ensure_visible_thumbs(cx);
            cx.notify();
        } else {
            self.status_msg = Some(("Error".to_owned(), false, Instant::now()));
            cx.notify();
        }
    }

    fn delete_selected(&mut self, cx: &mut Context<Self>) {
        if let Some(&idx) = self.filtered.get(self.viewport.selected()) {
            self.delete_item_at(idx, cx);
        }
    }

    fn request_wipe(&mut self, cx: &mut Context<Self>) {
        if let Some(at) = self.confirm_wipe
            && at.elapsed() <= Duration::from_secs(3)
        {
            self.confirm_wipe = None;
            if wipe().is_ok() {
                let _ = fs::remove_dir_all(thumb_dir());
                self.items.clear();
                self.filtered.clear();
                self.viewport.reset();
                self.status_msg = Some((
                    self.texts.t("escritorio.historial_borrado"),
                    true,
                    Instant::now(),
                ));
            }
            cx.notify();
            return;
        }
        self.confirm_wipe = Some(Instant::now());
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
                self.ensure_visible_thumbs(cx);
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
                self.ensure_visible_thumbs(cx);
                cx.notify();
            }
            return;
        }
        if key.eq_ignore_ascii_case("tab") {
            let next = if shift {
                self.filter.prev()
            } else {
                self.filter.next()
            };
            self.set_filter(next, cx);
            return;
        }
        if key.eq_ignore_ascii_case("enter") || key.eq_ignore_ascii_case("return") {
            self.copy_index(self.viewport.selected(), window);
            return;
        }
        if key.eq_ignore_ascii_case("delete") {
            self.delete_selected(cx);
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
                let single_line: String =
                    text.chars().filter(|&c| c != '\n' && c != '\r').collect();
                if !single_line.is_empty() {
                    self.query.push_str(&single_line);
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
            self.ensure_visible_thumbs(cx);
            cx.notify();
        }
    }
}

impl Render for ClipView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let m = self.metrics;
        let t = self.theme;

        let mut n_text = 0usize;
        let mut n_img = 0usize;
        for item in &self.items {
            match item.kind {
                ClipKind::Text => n_text += 1,
                ClipKind::Image => n_img += 1,
            }
        }
        let n_all = n_text + n_img;

        let confirming = self
            .confirm_wipe
            .is_some_and(|at| at.elapsed() <= Duration::from_secs(3));
        let wipe_label = if confirming {
            self.texts.t("escritorio.confirmar_borrar")
        } else {
            self.texts.t("escritorio.borrar_todo")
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
                        .child(self.texts.t("escritorio.clip_buscar")),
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

        let make_tab = |id: &'static str, label: String, target: ClipFilter, active: bool| {
            div()
                .id(id)
                .h_full()
                .px(px(m.inner_pad * 0.85))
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
                .text_size(px(m.font_size_small))
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(if active { t.text } else { t.subtext })
                .whitespace_nowrap()
                .hover(move |s| {
                    s.bg(if active {
                        t.slot_active_bg
                    } else {
                        t.slot_hover_bg
                    })
                    .border_color(if active {
                        t.slot_active_border
                    } else {
                        t.slot_hover_border
                    })
                })
                .on_click(cx.listener(move |view, _ev, _win, cx| {
                    view.set_filter(target, cx);
                }))
                .child(label)
        };

        let wipe_btn = div()
            .id("clip-wipe-btn")
            .h_full()
            .px(px(m.inner_pad * 0.8))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(m.radius_control))
            .border_1()
            .bg(if confirming {
                t.danger_hover_bg
            } else {
                t.danger_bg
            })
            .border_color(t.danger_border)
            .text_size(px(m.font_size_small))
            .font_weight(FontWeight::MEDIUM)
            .text_color(t.danger_text)
            .whitespace_nowrap()
            .hover(move |s| s.bg(t.danger_hover_bg))
            .on_click(cx.listener(|view, _ev, _win, cx| {
                view.request_wipe(cx);
            }))
            .child(wipe_label);

        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .h(px(m.header_height))
            .gap(px(m.row_gap * 1.5))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_1()
                    .min_w_0()
                    .h_full()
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
                    .child(search_content),
            )
            .child(make_tab(
                "clip-tab-all",
                self.texts
                    .t_fill("escritorio.clip_todo", &[("total", &n_all.to_string())]),
                ClipFilter::All,
                self.filter == ClipFilter::All,
            ))
            .child(make_tab(
                "clip-tab-text",
                self.texts
                    .t_fill("escritorio.clip_texto", &[("total", &n_text.to_string())]),
                ClipFilter::Text,
                self.filter == ClipFilter::Text,
            ))
            .child(make_tab(
                "clip-tab-img",
                self.texts
                    .t_fill("escritorio.clip_imagenes", &[("total", &n_img.to_string())]),
                ClipFilter::Image,
                self.filter == ClipFilter::Image,
            ))
            .child(wipe_btn);

        let total_filtered = self.filtered.len();
        let range = self.viewport.visible_range(total_filtered, m.visible_rows);
        let selected = self.viewport.selected();
        let list_h = (m.visible_rows as f32) * m.row_height
            + (m.visible_rows.saturating_sub(1) as f32) * m.row_gap;

        let mut list = div()
            .flex()
            .flex_col()
            .w_full()
            .h(px(list_h))
            .gap(px(m.row_gap));

        if total_filtered == 0 {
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
                    .child(self.texts.t("escritorio.clip_vacio")),
            );
        } else {
            for pos in range {
                let Some(&idx) = self.filtered.get(pos) else {
                    continue;
                };
                let Some(item) = self.items.get(idx) else {
                    continue;
                };
                let is_selected = pos == selected;

                let thumb = if item.kind == ClipKind::Image && !item.id.is_empty() {
                    let path = thumb_path(&item.id);
                    path.is_file().then_some(path)
                } else {
                    None
                };

                let leading = match thumb {
                    Some(path) => img(path)
                        .w(px(m.icon_size + 4.0))
                        .h(px(m.icon_size + 4.0))
                        .rounded(px(m.radius_badge))
                        .object_fit(ObjectFit::Cover)
                        .into_any_element(),
                    None => {
                        let (label, bg, fg) = match item.kind {
                            ClipKind::Text => ("TXT", t.visual_badge_bg, t.visual_badge_text),
                            ClipKind::Image => ("IMG", t.bg_badge_bg, t.bg_badge_text),
                        };
                        div()
                            .w(px(m.icon_size + 4.0))
                            .h(px(m.icon_size + 2.0))
                            .rounded(px(m.radius_badge))
                            .bg(bg)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(m.font_size_small * 0.85))
                            .font_weight(FontWeight::BOLD)
                            .text_color(fg)
                            .child(label)
                            .into_any_element()
                    }
                };

                let del_size = (m.row_height - m.row_pad * 2.0 - 4.0).max(22.0);
                let del_btn = div()
                    .id(("clip-del", idx))
                    .w(px(del_size))
                    .h(px(del_size))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(m.radius_badge))
                    .bg(t.danger_bg)
                    .border_1()
                    .border_color(t.danger_border)
                    .text_size(px(m.font_size_small))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.danger_text)
                    .hover(move |s| s.bg(t.danger_hover_bg))
                    .on_click(cx.listener(move |view, _ev, _win, cx| {
                        view.delete_item_at(idx, cx);
                    }))
                    .child("✕");

                let row = div()
                    .id(("clip-row", idx))
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .h(px(m.row_height))
                    .px(px(m.row_pad + 3.0))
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
                    .child(
                        div()
                            .id(("clip-pick", idx))
                            .flex()
                            .flex_row()
                            .items_center()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .gap(px(m.row_gap * 2.0))
                            .on_click(cx.listener(move |view, _ev, window, _cx| {
                                view.copy_index(pos, window);
                            }))
                            .child(leading)
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_w_0()
                                    .justify_center()
                                    .child(
                                        div()
                                            .text_size(px(m.font_size_normal))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(t.text)
                                            .truncate()
                                            .child(item.preview.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(m.font_size_small))
                                            .text_color(t.subtext)
                                            .truncate()
                                            .child(item.meta.clone()),
                                    ),
                            ),
                    )
                    .child(del_btn);

                list = list.child(row);
            }
        }

        let footer_left = if let Some((msg, ok, _)) = &self.status_msg {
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
                        .t_fill("escritorio.clip_items", &[("total", &n_all.to_string())]),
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
                    .child(self.texts.t("escritorio.clip_ayuda")),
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

        // Marco exterior concéntrico flotante encima de Ironbar.
        div()
            .id("md-clip-root")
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

fn load_items() -> Vec<ClipItem> {
    list()
        .unwrap_or_default()
        .iter()
        .map(classify_clip_entry)
        .collect()
}

fn thumb_dir() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("md-clip-thumbs")
}

fn thumb_path(id: &str) -> PathBuf {
    thumb_dir().join(format!("{id}.png"))
}

fn generate_thumb(line: &str, dest: &std::path::Path) -> bool {
    let Ok(bytes) = decode(line) else {
        return false;
    };
    let Ok(decoded) = image::load_from_memory(&bytes) else {
        return false;
    };
    let _ = fs::create_dir_all(thumb_dir());
    let thumb = decoded.thumbnail(64, 64);
    thumb.save(dest).is_ok()
}

/// Lista el historial desde `cliphist list`.
fn list() -> Result<Vec<md_core::ClipEntry>, std::io::Error> {
    let output = Command::new("cliphist").arg("list").output()?;
    if !output.status.success() {
        return Err(std::io::Error::other("cliphist list terminó con error"));
    }
    Ok(parse_clip_list(&String::from_utf8_lossy(&output.stdout)))
}

/// Copia la entrada al portapapeles: `cliphist decode` → `wl-copy`.
fn copy(line: &str) -> Result<(), std::io::Error> {
    let decoded = decode(line)?;
    let mut wl = Command::new("wl-copy").stdin(Stdio::piped()).spawn()?;
    if let Some(mut stdin) = wl.stdin.take() {
        stdin.write_all(&decoded)?;
    }
    let status = wl.wait()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other("wl-copy terminó con error"))
    }
}

/// Decodifica una entrada (devuelve su contenido).
fn decode(line: &str) -> Result<Vec<u8>, std::io::Error> {
    let mut clip = Command::new("cliphist")
        .arg("decode")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = clip.stdin.take() {
        stdin.write_all(line.as_bytes())?;
        stdin.write_all(b"\n")?;
    }
    let mut decoded = Vec::new();
    if let Some(mut stdout) = clip.stdout.take() {
        stdout.read_to_end(&mut decoded)?;
    }
    let status = clip.wait()?;
    if status.success() {
        Ok(decoded)
    } else {
        Err(std::io::Error::other("cliphist decode terminó con error"))
    }
}

/// Borra una entrada.
fn delete(line: &str) -> Result<(), std::io::Error> {
    let mut clip = Command::new("cliphist")
        .arg("delete")
        .stdin(Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = clip.stdin.take() {
        stdin.write_all(line.as_bytes())?;
        stdin.write_all(b"\n")?;
    }
    let status = clip.wait()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other("cliphist delete terminó con error"))
    }
}

/// Borra todo el historial.
fn wipe() -> Result<(), std::io::Error> {
    let status = Command::new("cliphist").arg("wipe").status()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other("cliphist wipe terminó con error"))
    }
}
