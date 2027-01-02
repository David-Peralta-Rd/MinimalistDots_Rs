//! Subcomando `launcher`: lanzador minimalista nativo en Rust con GPUI (`LayerShell`).
//!
//! Usa el servicio residente unificado (`crate::ui_host`) para abrir en <1 ms
//! al pulsar `Super + A`.

use std::process::{Command, Stdio};
use std::sync::Arc;

use gpui::{
    AppContext, AsyncApp, Bounds, Context, FocusHandle, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ObjectFit, ParentElement, Render, ScrollDelta,
    ScrollEvent, SharedString, StatefulInteractiveElement, Styled, StyledImage, Window,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, div, img,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point, px, size,
};
use md_core::{LauncherItem, LauncherMetrics, ListViewport, exec_args, rank_launcher_items};

use crate::gpui_theme::GpuiTheme;
use crate::ui_host::{self, HostState};

/// Punto de entrada de `md launcher [--daemon] [--open] [--panel <nombre>]`.
pub fn run(
    daemon: bool,
    open: bool,
    panel: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    if daemon {
        let initial = panel.or(open.then_some("launcher"));
        return ui_host::run_daemon(initial);
    }

    ui_host::trigger_or_spawn("launcher:toggle", "launcher")
}

/// Abre la ventana `LayerShell` centrada arriba dentro del demonio GPUI.
pub(crate) async fn open_window(
    cx: &mut AsyncApp,
    state: &HostState,
) -> Option<WindowHandle<LauncherView>> {
    let monitor = ui_host::focused_monitor_geometry();
    let (display_id, screen_w, screen_h) =
        cx.update(|cx| ui_host::resolve_target_display(cx, monitor));
    let metrics = LauncherMetrics::from_screen(screen_w, screen_h);

    let items = Arc::clone(&state.launcher_items);
    let theme = state.theme;
    let prompt = state.launcher_prompt.clone();

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(px(0.0), px(0.0)),
            size: size(px(metrics.window_width), px(metrics.window_height)),
        })),
        titlebar: None,
        focus: true,
        show: true,
        display_id,
        app_id: Some("md.launcher".to_owned()),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: "md.launcher".to_owned(),
            layer: Layer::Overlay,
            anchor: Anchor::TOP,
            exclusive_zone: None,
            exclusive_edge: None,
            margin: Some((px(metrics.top_margin), px(0.0), px(0.0), px(0.0))),
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
        }),
        ..Default::default()
    };

    let task = cx.update(|cx| {
        cx.open_window(options, move |window, cx| {
            cx.new(|cx| LauncherView::new(items, theme, metrics, prompt, window, cx))
        })
    });

    task.await.ok()
}

/// Vista principal del lanzador minimalista centrado superior.
pub(crate) struct LauncherView {
    items: Arc<Vec<LauncherItem>>,
    filtered: Vec<usize>,
    viewport: ListViewport,
    query: String,
    prompt: SharedString,
    theme: GpuiTheme,
    metrics: LauncherMetrics,
    focus_handle: FocusHandle,
}

impl LauncherView {
    fn new(
        items: Arc<Vec<LauncherItem>>,
        theme: GpuiTheme,
        metrics: LauncherMetrics,
        prompt: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        let filtered = rank_launcher_items(&items, "");

        Self {
            items,
            filtered,
            viewport: ListViewport::new(),
            query: String::new(),
            prompt,
            theme,
            metrics,
            focus_handle,
        }
    }

    fn update_query(&mut self, cx: &mut Context<Self>) {
        self.filtered = rank_launcher_items(&self.items, &self.query);
        self.viewport.reset();
        cx.notify();
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self
            .viewport
            .move_selection(delta, self.filtered.len(), self.metrics.visible_slots)
        {
            cx.notify();
        }
    }

    fn launch_index(&mut self, pos: usize, window: &mut Window) {
        let Some(&item_idx) = self.filtered.get(pos) else {
            return;
        };
        if let Some(item) = self.items.get(item_idx) {
            let _ = launch_item(item);
        }
        window.remove_window();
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
        if key.eq_ignore_ascii_case("enter") || key.eq_ignore_ascii_case("return") {
            self.launch_index(self.viewport.selected(), window);
            return;
        }
        if key.eq_ignore_ascii_case("left") || key.eq_ignore_ascii_case("up") {
            self.move_selection(-1, cx);
            return;
        }
        if key.eq_ignore_ascii_case("right") || key.eq_ignore_ascii_case("down") {
            self.move_selection(1, cx);
            return;
        }
        if key.eq_ignore_ascii_case("tab") {
            self.move_selection(if shift { -1 } else { 1 }, cx);
            return;
        }
        if key.eq_ignore_ascii_case("home") {
            if self
                .viewport
                .select(0, self.filtered.len(), self.metrics.visible_slots)
            {
                cx.notify();
            }
            return;
        }
        if key.eq_ignore_ascii_case("end") {
            let last = self.filtered.len().saturating_sub(1);
            if self
                .viewport
                .select(last, self.filtered.len(), self.metrics.visible_slots)
            {
                cx.notify();
            }
            return;
        }
        if key.eq_ignore_ascii_case("backspace") {
            if ctrl {
                self.query.clear();
            } else {
                self.query.pop();
            }
            self.update_query(cx);
            return;
        }
        if ctrl && key.eq_ignore_ascii_case("u") {
            self.query.clear();
            self.update_query(cx);
            return;
        }
        if ctrl && key.eq_ignore_ascii_case("v") {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                let single_line: String =
                    text.chars().filter(|&c| c != '\n' && c != '\r').collect();
                if !single_line.is_empty() {
                    self.query.push_str(&single_line);
                    self.update_query(cx);
                }
            }
            return;
        }
        if ctrl || alt || platform {
            return;
        }
        if key.eq_ignore_ascii_case("space") {
            self.query.push(' ');
            self.update_query(cx);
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
                self.update_query(cx);
            }
        }
    }

    fn on_scroll_wheel(
        &mut self,
        event: &ScrollEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let changed = match event.delta {
            ScrollDelta::Lines(p) => {
                let delta = if p.x.abs() > p.y.abs() { -p.x } else { -p.y };
                self.viewport
                    .scroll_lines(delta, self.filtered.len(), self.metrics.visible_slots)
            }
            ScrollDelta::Pixels(p) => {
                let (px_x, px_y) = (f32::from(p.x), f32::from(p.y));
                let delta = if px_x.abs() > px_y.abs() {
                    -px_x
                } else {
                    -px_y
                };
                self.viewport.scroll_pixels(
                    delta,
                    self.metrics.slot_size.max(36.0),
                    self.filtered.len(),
                    self.metrics.visible_slots,
                )
            }
        };
        if changed {
            cx.notify();
        }
    }
}

impl Render for LauncherView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let m = self.metrics;
        let t = self.theme;
        let total = self.filtered.len();
        let range = self.viewport.visible_range(total, m.visible_slots);
        let selected = self.viewport.selected();

        let selected_name = self
            .filtered
            .get(selected)
            .and_then(|&idx| self.items.get(idx))
            .map(|item| item.name.clone())
            .unwrap_or_default();

        let counter = if total == 0 {
            "0/0".to_owned()
        } else {
            format!("{}/{}", selected + 1, total)
        };

        let mut icon_row = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .w_full()
            .h(px(m.slot_size))
            .gap(px(m.slot_gap));

        if total == 0 {
            icon_row = icon_row.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .h_full()
                    .text_size(px(m.font_size_caption))
                    .text_color(t.subtext)
                    .child("—"),
            );
        } else {
            for pos in range {
                let Some(&item_idx) = self.filtered.get(pos) else {
                    continue;
                };
                let Some(item) = self.items.get(item_idx) else {
                    continue;
                };
                let is_selected = pos == selected;

                let icon_visual = match &item.icon {
                    Some(path) => img(path.clone())
                        .w(px(m.icon_size))
                        .h(px(m.icon_size))
                        .rounded(px(m.radius_icon))
                        .object_fit(ObjectFit::Contain)
                        .into_any_element(),
                    None => {
                        let initial: String = item
                            .name
                            .chars()
                            .next()
                            .map(|c| c.to_uppercase().to_string())
                            .unwrap_or_else(|| "?".to_owned());
                        div()
                            .w(px(m.icon_size))
                            .h(px(m.icon_size))
                            .rounded(px(m.radius_icon))
                            .bg(t.badge_bg)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(m.font_size_search))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.badge_text)
                            .child(initial)
                            .into_any_element()
                    }
                };

                let slot = div()
                    .id(("app-slot", pos))
                    .w(px(m.slot_size))
                    .h(px(m.slot_size))
                    .p(px(m.slot_pad))
                    .flex()
                    .items_center()
                    .justify_center()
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
                    .on_hover(cx.listener(move |view, hovered: &bool, _window, cx| {
                        if *hovered && view.viewport.hover(pos, view.filtered.len()) {
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |view, _event, window, _cx| {
                        view.launch_index(pos, window);
                    }))
                    .child(icon_visual);

                icon_row = icon_row.child(slot);
            }
        }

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
                        .h(px(m.font_size_search * 1.15))
                        .bg(t.cursor),
                )
                .child(
                    div()
                        .text_size(px(m.font_size_search))
                        .text_color(t.subtext)
                        .truncate()
                        .child(self.prompt.clone()),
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
                        .text_size(px(m.font_size_search))
                        .text_color(t.text)
                        .truncate()
                        .child(self.query.clone()),
                )
                .child(
                    div()
                        .ml(px(1.0))
                        .w(px(1.5))
                        .h(px(m.font_size_search * 1.15))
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
            .gap(px(m.slot_gap))
            .rounded(px(m.radius_control))
            .bg(t.search_bg)
            .border_1()
            .border_color(t.search_border)
            .child(
                div()
                    .text_size(px(m.font_size_search))
                    .text_color(t.subtext)
                    .child("⌕"),
            )
            .child(search_content)
            .child(
                div()
                    .text_size(px(m.font_size_caption))
                    .text_color(t.subtext)
                    .whitespace_nowrap()
                    .child(counter),
            );

        let caption = div()
            .flex()
            .items_center()
            .justify_center()
            .w_full()
            .h(px(m.caption_height))
            .px(px(m.slot_pad))
            .text_size(px(m.font_size_caption))
            .font_weight(FontWeight::MEDIUM)
            .text_color(if total == 0 { t.subtext } else { t.text })
            .truncate()
            .text_center()
            .child(selected_name);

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
            .child(icon_row)
            .child(caption);

        // Marco exterior concéntrico (R_ext = R_int + frame_gap + outer_border).
        div()
            .id("md-launcher-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_scroll(cx.listener(Self::on_scroll_wheel))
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

/// Lanza la aplicación (con `footclient` si `Terminal=true`).
fn launch_item(item: &LauncherItem) -> Result<(), std::io::Error> {
    let args = exec_args(&item.exec);
    if args.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "línea Exec vacía",
        ));
    }
    let mut command = if item.terminal {
        let mut command = Command::new("footclient");
        command.args(&args);
        command
    } else {
        let mut command = Command::new(&args[0]);
        command.args(&args[1..]);
        command
    };
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}
