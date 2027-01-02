//! Subcomando `menu`: dmenu genérico nativo en GPUI (`LayerShell`).
//!
//! Mantiene la interfaz pública `run_entries` / `run` para `md menu`,
//! `md pomodoro` y los flujos CLI de `md ai`. Se muestra flotando sobre
//! Ironbar dentro del demonio residente unificado (`crate::ui_host`).

use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use gpui::{
    AppContext, AsyncApp, Bounds, Context, FocusHandle, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ObjectFit, ParentElement, Render, ScrollDelta,
    ScrollEvent, StatefulInteractiveElement, Styled, StyledImage, Window,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, div, img,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point, px, size,
};
use md_core::{ListViewport, MenuEntry, MenuMode, ProcessMetrics, parse_dmenu_line};
use serde::{Deserialize, Serialize};

use crate::gpui_theme::GpuiTheme;
use crate::i18n::Texts;
use crate::ui_host::{self, HostState};

static REQ_SEQ: AtomicU64 = AtomicU64::new(1);

/// Argumentos del subcomando `menu`.
pub struct Args {
    pub prompt: String,
    pub raw: bool,
    pub delete_cmd: Option<String>,
    pub wipe_cmd: Option<String>,
}

/// Resultado de una invocación del menú genérico.
#[derive(Debug)]
pub enum MenuResult {
    Selected(usize),
    Typed(String),
    Cancelled,
    Delete(usize),
    Wipe,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MenuRequestEntry {
    label: String,
    icon: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MenuRequest {
    entries: Vec<MenuRequestEntry>,
    prompt: String,
    can_delete: bool,
    can_wipe: bool,
    submit_empty: bool,
    wipe_label: String,
    confirm_wipe_label: String,
    menu_width: Option<u32>,
    menu_height: Option<u32>,
}

#[allow(clippy::too_many_arguments)]
pub fn run_entries(
    entries: &[MenuEntry],
    prompt: &str,
    can_delete: bool,
    can_wipe: bool,
    submit_empty: bool,
    wipe_label: Option<&str>,
    confirm_wipe_label: Option<&str>,
    menu_width: Option<u32>,
    menu_height: Option<u32>,
) -> Result<MenuResult, Box<dyn std::error::Error>> {
    let req = MenuRequest {
        entries: entries
            .iter()
            .map(|e| MenuRequestEntry {
                label: e.label.clone(),
                icon: crate::util::thumbnail(&e.icon),
            })
            .collect(),
        prompt: prompt.to_owned(),
        can_delete,
        can_wipe,
        submit_empty,
        wipe_label: wipe_label.unwrap_or("🧹 Borrar todo").to_owned(),
        confirm_wipe_label: confirm_wipe_label
            .unwrap_or("¿Seguro? Pulsa otra vez")
            .to_owned(),
        menu_width,
        menu_height,
    };

    let seq = REQ_SEQ.fetch_add(1, Ordering::Relaxed);
    let req_path =
        std::env::temp_dir().join(format!("md-menu-req-{}-{seq}.json", std::process::id()));
    fs::write(&req_path, serde_json::to_string(&req)?)?;

    let raw = ui_host::request_menu(&req_path);
    let _ = fs::remove_file(&req_path);
    let raw = raw?;

    let value: serde_json::Value = serde_json::from_str(&raw).unwrap_or(serde_json::json!({}));
    let kind = value
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("cancelled");
    match kind {
        "selected" => {
            let idx = value.get("index").and_then(|v| v.as_i64()).unwrap_or(-1);
            if idx >= 0 {
                Ok(MenuResult::Selected(idx as usize))
            } else {
                Ok(MenuResult::Cancelled)
            }
        }
        "typed" => {
            let q = value
                .get("query")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_owned();
            Ok(MenuResult::Typed(q))
        }
        "delete" => {
            let idx = value.get("index").and_then(|v| v.as_i64()).unwrap_or(-1);
            if idx >= 0 {
                Ok(MenuResult::Delete(idx as usize))
            } else {
                Ok(MenuResult::Cancelled)
            }
        }
        "wipe" => Ok(MenuResult::Wipe),
        _ => Ok(MenuResult::Cancelled),
    }
}

/// Abre la ventana `LayerShell` del menú genérico flotando sobre Ironbar.
pub(crate) async fn open_window(
    cx: &mut AsyncApp,
    state: &HostState,
    req_path: PathBuf,
    reply: async_channel::Sender<String>,
) -> Option<WindowHandle<MenuView>> {
    let raw = fs::read_to_string(&req_path).ok();
    let req: Option<MenuRequest> = raw.and_then(|s| serde_json::from_str(&s).ok());
    let Some(req) = req else {
        let _ = reply.try_send(r#"{"type":"cancelled"}"#.to_owned());
        return None;
    };

    let monitor = ui_host::focused_monitor_geometry();
    let (display_id, screen_w, screen_h) =
        cx.update(|cx| ui_host::resolve_target_display(cx, monitor));
    let mut metrics = ProcessMetrics::from_screen(screen_w, screen_h);

    if let Some(w) = req.menu_width {
        metrics.window_width = (w as f32).clamp(280.0, (screen_w * 0.92).max(280.0));
    }
    if let Some(h) = req.menu_height {
        let max_h = (screen_h * 0.85).max(240.0);
        let desired_h = (h as f32).clamp(240.0, max_h);
        let chrome_y = 2.0
            * (metrics.frame_gap + metrics.outer_border + metrics.inner_pad + metrics.inner_border);
        let fixed_h =
            chrome_y + metrics.header_height + metrics.footer_height + metrics.section_gap * 2.0;
        let avail_list_h = (desired_h - fixed_h).max(metrics.row_height * 3.0);
        metrics.visible_rows = (((avail_list_h + metrics.row_gap)
            / (metrics.row_height + metrics.row_gap))
            .floor() as usize)
            .clamp(3, 10);
        let list_h = (metrics.visible_rows as f32) * metrics.row_height
            + (metrics.visible_rows.saturating_sub(1) as f32) * metrics.row_gap;
        metrics.window_height = (fixed_h + list_h).round();
    }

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
        app_id: Some("md.menu".to_owned()),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: "md.menu".to_owned(),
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
            cx.new(|cx| MenuView::new(req, reply, theme, metrics, texts, window, cx))
        })
    });

    task.await.ok()
}

/// Vista genérica de menú `dmenu` flotante sobre Ironbar.
pub(crate) struct MenuView {
    entries: Vec<MenuEntry>,
    filtered: Vec<usize>,
    query: String,
    viewport: ListViewport,
    prompt: String,
    can_delete: bool,
    can_wipe: bool,
    submit_empty: bool,
    wipe_label: String,
    confirm_wipe_label: String,
    confirm_wipe: Option<Instant>,
    reply: Option<async_channel::Sender<String>>,
    theme: GpuiTheme,
    metrics: ProcessMetrics,
    texts: Texts,
    focus_handle: FocusHandle,
}

impl Drop for MenuView {
    fn drop(&mut self) {
        if let Some(reply) = self.reply.take() {
            let _ = reply.try_send(r#"{"type":"cancelled"}"#.to_owned());
        }
    }
}

impl MenuView {
    fn new(
        req: MenuRequest,
        reply: async_channel::Sender<String>,
        theme: GpuiTheme,
        metrics: ProcessMetrics,
        texts: Texts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        let entries: Vec<MenuEntry> = req
            .entries
            .into_iter()
            .map(|e| MenuEntry {
                label: e.label,
                icon: e.icon,
                extra: String::new(),
            })
            .collect();
        let filtered = md_core::filter(&entries, "", MenuMode::Dmenu);

        Self {
            entries,
            filtered,
            query: String::new(),
            viewport: ListViewport::new(),
            prompt: req.prompt,
            can_delete: req.can_delete,
            can_wipe: req.can_wipe,
            submit_empty: req.submit_empty,
            wipe_label: req.wipe_label,
            confirm_wipe_label: req.confirm_wipe_label,
            confirm_wipe: None,
            reply: Some(reply),
            theme,
            metrics,
            texts,
            focus_handle,
        }
    }

    fn finish(&mut self, payload: String, window: &mut Window) {
        if let Some(reply) = self.reply.take() {
            let _ = reply.try_send(payload);
        }
        window.remove_window();
    }

    fn refilter(&mut self, cx: &mut Context<Self>) {
        self.filtered = md_core::filter(&self.entries, &self.query, MenuMode::Dmenu);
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

    fn select_pos(&mut self, pos: usize, window: &mut Window) {
        if let Some(&orig_idx) = self.filtered.get(pos) {
            let payload = serde_json::json!({ "type": "selected", "index": orig_idx }).to_string();
            self.finish(payload, window);
        } else if self.filtered.is_empty() && self.submit_empty {
            let payload = serde_json::json!({ "type": "typed", "query": self.query }).to_string();
            self.finish(payload, window);
        }
    }

    fn delete_pos(&mut self, pos: usize, window: &mut Window) {
        if !self.can_delete {
            return;
        }
        if let Some(&orig_idx) = self.filtered.get(pos) {
            let payload = serde_json::json!({ "type": "delete", "index": orig_idx }).to_string();
            self.finish(payload, window);
        }
    }

    fn request_wipe(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_wipe {
            return;
        }
        if let Some(at) = self.confirm_wipe
            && at.elapsed() <= Duration::from_secs(3)
        {
            self.confirm_wipe = None;
            self.finish(r#"{"type":"wipe"}"#.to_owned(), window);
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

        if key.eq_ignore_ascii_case("escape") {
            self.finish(r#"{"type":"cancelled"}"#.to_owned(), window);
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
            self.select_pos(self.viewport.selected(), window);
            return;
        }
        if key.eq_ignore_ascii_case("delete") && self.can_delete {
            self.delete_pos(self.viewport.selected(), window);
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

impl Render for MenuView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let m = self.metrics;
        let t = self.theme;
        let total = self.filtered.len();
        let selected = self.viewport.selected();
        let range = self.viewport.visible_range(total, m.visible_rows);

        let placeholder = if self.prompt.is_empty() {
            self.texts.t("escritorio.menu_buscar")
        } else {
            self.prompt.clone()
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
                        .child(placeholder),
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

        let mut header = div()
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
            );

        if self.can_wipe {
            let confirming = self
                .confirm_wipe
                .is_some_and(|at| at.elapsed() <= Duration::from_secs(3));
            let label = if confirming {
                self.confirm_wipe_label.clone()
            } else {
                self.wipe_label.clone()
            };
            header = header.child(
                div()
                    .id("menu-wipe-btn")
                    .h_full()
                    .px(px(m.inner_pad * 0.85))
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
                    .text_color(t.danger_text)
                    .whitespace_nowrap()
                    .hover(move |s| s.bg(t.danger_hover_bg))
                    .on_click(cx.listener(|view, _ev, window, cx| {
                        view.request_wipe(window, cx);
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
                    .child(self.texts.t("escritorio.menu_vacio")),
            );
        } else {
            for pos in range {
                let Some(&orig_idx) = self.filtered.get(pos) else {
                    continue;
                };
                let Some(entry) = self.entries.get(orig_idx) else {
                    continue;
                };
                let is_selected = pos == selected;

                let mut pick_area = div()
                    .id(("menu-pick", orig_idx))
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .gap(px(m.row_gap * 2.0))
                    .on_click(cx.listener(move |view, _ev, window, _cx| {
                        view.select_pos(pos, window);
                    }));

                if !entry.icon.is_empty() {
                    let path = PathBuf::from(&entry.icon);
                    if path.is_file() {
                        pick_area = pick_area.child(
                            img(path)
                                .w(px(m.icon_size))
                                .h(px(m.icon_size))
                                .rounded(px(m.radius_badge))
                                .object_fit(ObjectFit::Cover),
                        );
                    }
                }

                pick_area = pick_area.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(m.font_size_normal))
                        .font_weight(if is_selected {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(t.text)
                        .truncate()
                        .child(entry.label.clone()),
                );

                let mut row = div()
                    .id(("menu-row", orig_idx))
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .h(px(m.row_height))
                    .px(px(m.row_pad + 4.0))
                    .gap(px(m.row_gap * 1.5))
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
                    .child(pick_area);

                if self.can_delete {
                    let del_size = (m.row_height - m.row_pad * 2.0 - 4.0).max(22.0);
                    row = row.child(
                        div()
                            .id(("menu-del", orig_idx))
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
                            .text_color(t.danger_text)
                            .hover(move |s| s.bg(t.danger_hover_bg))
                            .on_click(cx.listener(move |view, _ev, window, _cx| {
                                view.delete_pos(pos, window);
                            }))
                            .child("✕"),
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
                    .text_size(px(m.font_size_small))
                    .text_color(t.subtext)
                    .child(if total == 0 {
                        "0/0".to_owned()
                    } else {
                        format!("{}/{}", selected + 1, total)
                    }),
            )
            .child(
                div()
                    .text_size(px(m.font_size_small * 0.9))
                    .text_color(t.subtext)
                    .whitespace_nowrap()
                    .child(self.texts.t("escritorio.menu_ayuda")),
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
            .id("md-menu-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_scroll(cx.listener(Self::on_scroll))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|view, _ev, window, _cx| {
                    view.finish(r#"{"type":"cancelled"}"#.to_owned(), window);
                }),
            )
            .size_full()
            .p(px(m.frame_gap))
            .rounded(px(m.radius_outer))
            .bg(t.outer_bg)
            .border_1()
            .border_color(t.outer_border)
            .child(inner_card)
    }
}

pub fn run(args: &Args) -> Result<(), Box<dyn std::error::Error>> {
    let mut entries = read_entries(args.raw)?;

    loop {
        let result = run_entries(
            &entries,
            &args.prompt,
            args.delete_cmd.is_some(),
            args.wipe_cmd.is_some(),
            !args.raw,
            None,
            None,
            None,
            None,
        )?;

        match result {
            MenuResult::Selected(index) => {
                if let Some(entry) = entries.get(index) {
                    println!("{}", entry.label);
                    return Ok(());
                }
            }
            MenuResult::Typed(query) => {
                println!("{query}");
                return Ok(());
            }
            MenuResult::Cancelled => {
                std::process::exit(1);
            }
            MenuResult::Delete(index) => {
                if let Some(cmd) = &args.delete_cmd
                    && let Some(entry) = entries.get(index)
                {
                    let label = entry.label.clone();
                    entries.remove(index);
                    run_with_stdin(cmd, &label)?;
                }
            }
            MenuResult::Wipe => {
                if let Some(cmd) = &args.wipe_cmd {
                    entries.clear();
                    run_command(cmd)?;
                }
            }
        }
    }
}

/// Lee todas las líneas de stdin y las convierte en entradas de menú.
fn read_entries(raw: bool) -> Result<Vec<MenuEntry>, std::io::Error> {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input)?;
    let mut entries: Vec<MenuEntry> = input
        .lines()
        .map(|line| parse_dmenu_line(line, raw))
        .collect();
    if entries
        .last()
        .is_some_and(|entry| entry.label.is_empty() && entry.icon.is_empty())
    {
        entries.pop();
    }
    Ok(entries)
}

/// Ejecuta `sh -c <cmd>` pasándole `input` por stdin (para borrar una entrada).
fn run_with_stdin(cmd: &str, input: &str) -> Result<(), std::io::Error> {
    let mut child = std::process::Command::new("sh")
        .arg("-c")
        .arg(cmd)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(input.as_bytes())?;
        stdin.write_all(b"\n")?;
    }
    child.wait()?;
    Ok(())
}

/// Ejecuta `sh -c <cmd>` sin entrada (para borrar todo).
fn run_command(cmd: &str) -> Result<(), std::io::Error> {
    let status = std::process::Command::new("sh")
        .arg("-c")
        .arg(cmd)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(format!(
            "el comando terminó con código {status}"
        )))
    }
}
