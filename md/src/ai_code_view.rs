//! Selector de proyectos de Antigravity (`md ai code`) nativo en GPUI (`LayerShell`).
//!
//! Flota centrado justo encima de Ironbar con el mismo tamaño adaptable que el
//! gestor de tareas y el portapapeles.

use std::path::PathBuf;

use gpui::{
    AppContext, AsyncApp, Bounds, Context, FocusHandle, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ParentElement, Render, ScrollDelta, ScrollEvent,
    StatefulInteractiveElement, Styled, Window, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, div,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point, px, size,
};
use md_core::{ListViewport, ProcessMetrics};

use crate::ai::{self, ProjectItem};
use crate::gpui_theme::GpuiTheme;
use crate::i18n::Texts;
use crate::ui_host::{self, HostState};

/// Abre la ventana `LayerShell` de selección de proyectos encima de Ironbar.
pub(crate) async fn open_window(
    cx: &mut AsyncApp,
    state: &HostState,
    initial_tool: &'static str,
) -> Option<WindowHandle<AiCodeView>> {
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
        app_id: Some("md.ai_code".to_owned()),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: "md.ai_code".to_owned(),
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
            cx.new(|cx| AiCodeView::new(initial_tool, theme, metrics, texts, window, cx))
        })
    });

    task.await.ok()
}

fn filter_projects(projects: &[ProjectItem], query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return (0..projects.len()).collect();
    }
    let mut hits: Vec<(u8, usize)> = projects
        .iter()
        .enumerate()
        .filter_map(|(idx, p)| {
            let s = md_core::score(&q, &p.name)
                .or_else(|| p.name.to_lowercase().contains(&q).then_some(3))?;
            Some((s, idx))
        })
        .collect();
    hits.sort_unstable();
    hits.into_iter().map(|(_, idx)| idx).collect()
}

fn compact_path(path: &std::path::Path) -> String {
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from)
        && let Ok(rel) = path.strip_prefix(&home)
    {
        return if rel.as_os_str().is_empty() {
            "~".to_owned()
        } else {
            format!("~/{}", rel.display())
        };
    }
    path.display().to_string()
}

/// Vista principal del selector de proyectos flotante sobre Ironbar.
pub(crate) struct AiCodeView {
    projects: Vec<ProjectItem>,
    filtered: Vec<usize>,
    root_dir: PathBuf,
    tool: &'static str,
    query: String,
    viewport: ListViewport,
    theme: GpuiTheme,
    metrics: ProcessMetrics,
    texts: Texts,
    focus_handle: FocusHandle,
}

impl AiCodeView {
    fn new(
        initial_tool: &'static str,
        theme: GpuiTheme,
        metrics: ProcessMetrics,
        texts: Texts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        let root_dir = ai::projects_dir_public();
        let projects = ai::list_projects();
        let filtered = filter_projects(&projects, "");

        Self {
            projects,
            filtered,
            root_dir,
            tool: if initial_tool == "ide" {
                "ide"
            } else {
                "antigravity"
            },
            query: String::new(),
            viewport: ListViewport::new(),
            theme,
            metrics,
            texts,
            focus_handle,
        }
    }

    fn refilter(&mut self, cx: &mut Context<Self>) {
        self.filtered = filter_projects(&self.projects, &self.query);
        self.viewport.reset();
        cx.notify();
    }

    fn set_tool(&mut self, tool: &'static str, cx: &mut Context<Self>) {
        if self.tool != tool {
            self.tool = tool;
            cx.notify();
        }
    }

    fn toggle_tool(&mut self, cx: &mut Context<Self>) {
        self.tool = if self.tool == "ide" {
            "antigravity"
        } else {
            "ide"
        };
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

    fn open_index(&mut self, pos: usize, window: &mut Window) {
        let Some(&idx) = self.filtered.get(pos) else {
            return;
        };
        let Some(project) = self.projects.get(idx) else {
            return;
        };
        let tool = self.tool;
        let path = project.path.clone();
        std::thread::spawn(move || {
            ai::launch_project_gui(tool, &path);
        });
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
        if key.eq_ignore_ascii_case("tab") {
            self.toggle_tool(cx);
            return;
        }
        if key.eq_ignore_ascii_case("enter") || key.eq_ignore_ascii_case("return") {
            self.open_index(self.viewport.selected(), window);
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

impl Render for AiCodeView {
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
                        .child(self.texts.t("escritorio.aicode_buscar")),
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

        let make_tool_tab = |id: &'static str, label: &'static str, target: &'static str| {
            let active = self.tool == target;
            div()
                .id(id)
                .h_full()
                .px(px(m.inner_pad * 0.9))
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
                .hover(move |s| s.bg(t.slot_hover_bg).border_color(t.slot_hover_border))
                .on_click(cx.listener(move |view, _ev, _win, cx| {
                    view.set_tool(target, cx);
                }))
                .child(label)
        };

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
            .child(make_tool_tab(
                "aicode-tab-app",
                "Antigravity",
                "antigravity",
            ))
            .child(make_tool_tab("aicode-tab-ide", "IDE", "ide"));

        let list_h = (m.visible_rows as f32) * m.row_height
            + (m.visible_rows.saturating_sub(1) as f32) * m.row_gap;

        let mut list = div()
            .flex()
            .flex_col()
            .w_full()
            .h(px(list_h))
            .gap(px(m.row_gap));

        if total == 0 {
            let empty_text = if self.projects.is_empty() {
                let dir = compact_path(&self.root_dir);
                self.texts
                    .t_fill("escritorio.aicode_vacio", &[("dir", &dir)])
            } else {
                self.texts.t("escritorio.aicode_sin_resultados")
            };
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size_full()
                    .rounded(px(m.radius_control))
                    .bg(t.slot_idle_bg)
                    .px(px(m.inner_pad))
                    .text_size(px(m.font_size_normal))
                    .text_color(t.subtext)
                    .text_center()
                    .child(empty_text),
            );
        } else {
            for pos in range {
                let Some(&idx) = self.filtered.get(pos) else {
                    continue;
                };
                let Some(project) = self.projects.get(idx) else {
                    continue;
                };
                let is_selected = pos == selected;
                let initial = project
                    .name
                    .chars()
                    .next()
                    .map(|c| c.to_uppercase().to_string())
                    .unwrap_or_else(|| "?".to_owned());

                let mut badges_row = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(m.row_gap * 1.1));
                for &badge in &project.badges {
                    let (bg, fg) = match badge {
                        "Rust" => (t.danger_bg, t.danger_text),
                        "Python" => (t.visual_badge_bg, t.visual_badge_text),
                        "OCI" => (t.bg_badge_bg, t.bg_badge_text),
                        _ => (t.badge_bg, t.badge_text),
                    };
                    badges_row = badges_row.child(
                        div()
                            .px(px(m.row_pad * 1.2))
                            .py(px(2.0))
                            .rounded(px(m.radius_badge))
                            .bg(bg)
                            .text_size(px(m.font_size_small * 0.85))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(fg)
                            .whitespace_nowrap()
                            .child(badge),
                    );
                }

                let row = div()
                    .id(("aicode-row", idx))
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
                    .on_click(cx.listener(move |view, _ev, window, _cx| {
                        view.open_index(pos, window);
                    }))
                    .child(
                        div()
                            .w(px(m.icon_size))
                            .h(px(m.icon_size))
                            .rounded(px(m.radius_badge))
                            .bg(t.badge_bg)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(m.font_size_small))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.badge_text)
                            .child(initial),
                    )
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
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text)
                                    .truncate()
                                    .child(project.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(m.font_size_small))
                                    .text_color(t.subtext)
                                    .truncate()
                                    .child(compact_path(&project.path)),
                            ),
                    )
                    .child(badges_row);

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
            .gap(px(m.row_gap * 2.0))
            .child(
                div()
                    .text_size(px(m.font_size_small))
                    .text_color(t.subtext)
                    .truncate()
                    .child(compact_path(&self.root_dir)),
            )
            .child(
                div()
                    .text_size(px(m.font_size_small * 0.92))
                    .text_color(t.subtext)
                    .whitespace_nowrap()
                    .child(self.texts.t("escritorio.aicode_ayuda")),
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
            .id("md-aicode-root")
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
