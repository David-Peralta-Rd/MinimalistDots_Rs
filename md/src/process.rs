//! Subcomando `process`: gestor de tareas nativo en Rust con GPUI (`LayerShell`).
//!
//! Se posiciona centrado justo encima de Ironbar, lee `/proc` y el socket IPC
//! de Hyprland directamente (sin lanzar `ps`), y permite filtrar entre tareas
//! **Visuales**, de **Fondo** y **Todas**, ordenar por RAM/CPU y terminar tareas.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::process::{Command, Stdio};
use std::sync::Arc;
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
    IconIndex, ListViewport, ProcessMetrics, RawProcSample, TaskFilter, TaskItem, TaskKind,
    TaskSort, build_task_list, clean_cmdline, filter_and_sort_tasks, format_cpu, format_memory,
    parse_hypr_clients, parse_proc_stat,
};

use crate::gpui_theme::GpuiTheme;
use crate::i18n::Texts;
use crate::ui_host::{self, HostState};

const CLK_TCK: f64 = 100.0;
const PAGE_SIZE_KIB: u64 = 4;

/// Punto de entrada de `md process`: alterna el gestor en el servicio residente.
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    ui_host::trigger_or_spawn("process:toggle", "process")
}

/// Abre la ventana `LayerShell` centrada un poco arriba de Ironbar.
pub(crate) async fn open_window(
    cx: &mut AsyncApp,
    state: &HostState,
) -> Option<WindowHandle<ProcessView>> {
    let monitor = ui_host::focused_monitor_geometry();
    let (display_id, screen_w, screen_h) =
        cx.update(|cx| ui_host::resolve_target_display(cx, monitor));
    let metrics = ProcessMetrics::from_screen(screen_w, screen_h);

    let icons = Arc::clone(&state.icons);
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
        app_id: Some("md.process".to_owned()),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: "md.process".to_owned(),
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
            cx.new(|cx| ProcessView::new(icons, theme, metrics, texts, window, cx))
        })
    });

    task.await.ok()
}

/// Muestreador directo de `/proc` con caché de `cmdline` por `(pid, starttime)`.
struct ProcessSampler {
    my_uid: u32,
    prev_ticks: HashMap<u32, u64>,
    prev_at: Option<Instant>,
    cmdline_cache: HashMap<(u32, u64), String>,
}

impl ProcessSampler {
    fn new() -> Self {
        let my_uid = fs::metadata("/proc/self").map(|m| m.uid()).unwrap_or(1000);
        Self {
            my_uid,
            prev_ticks: HashMap::new(),
            prev_at: None,
            cmdline_cache: HashMap::new(),
        }
    }

    fn sample(&mut self) -> Vec<TaskItem> {
        let now = Instant::now();
        let dt_secs = self
            .prev_at
            .map(|prev| now.saturating_duration_since(prev).as_secs_f64())
            .unwrap_or(0.0);
        let use_delta = dt_secs >= 0.12;
        let uptime_ticks = read_uptime_ticks();

        let mut samples = Vec::with_capacity(96);
        let mut next_ticks = HashMap::with_capacity(96);
        let mut alive_keys = HashSet::with_capacity(96);

        if let Ok(entries) = fs::read_dir("/proc") {
            for entry in entries.flatten() {
                let Some(name) = entry.file_name().to_str().map(ToOwned::to_owned) else {
                    continue;
                };
                let Ok(pid) = name.parse::<u32>() else {
                    continue;
                };
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                if meta.uid() != self.my_uid {
                    continue;
                }
                let proc_dir = entry.path();
                let Ok(stat_raw) = fs::read_to_string(proc_dir.join("stat")) else {
                    continue;
                };
                let Some(stat) = parse_proc_stat(&stat_raw, PAGE_SIZE_KIB) else {
                    continue;
                };

                let cpu_tenths = if use_delta {
                    if let Some(&prev) = self.prev_ticks.get(&pid) {
                        let delta_ticks = stat.cpu_ticks.saturating_sub(prev) as f64;
                        ((delta_ticks * 10.0) / dt_secs).round().clamp(0.0, 9999.0) as u32
                    } else {
                        0
                    }
                } else {
                    let elapsed_ticks = uptime_ticks.saturating_sub(stat.starttime_ticks).max(1);
                    let pct = (stat.cpu_ticks as f64 / elapsed_ticks as f64) * 100.0;
                    (pct * 10.0).round().clamp(0.0, 9999.0) as u32
                };

                next_ticks.insert(pid, stat.cpu_ticks);
                let cache_key = (pid, stat.starttime_ticks);
                alive_keys.insert(cache_key);

                let cmdline = if let Some(cached) = self.cmdline_cache.get(&cache_key) {
                    cached.clone()
                } else {
                    let raw = fs::read(proc_dir.join("cmdline")).unwrap_or_default();
                    let cleaned = clean_cmdline(&raw);
                    self.cmdline_cache.insert(cache_key, cleaned.clone());
                    cleaned
                };

                samples.push(RawProcSample {
                    pid,
                    ppid: stat.ppid,
                    comm: stat.comm,
                    cmdline,
                    rss_kib: stat.rss_kib,
                    cpu_tenths,
                });
            }
        }

        self.prev_ticks = next_ticks;
        self.prev_at = Some(now);
        self.cmdline_cache.retain(|k, _| alive_keys.contains(k));

        let windows = ui_host::hypr_ipc_request(b"j/clients")
            .map(|raw| parse_hypr_clients(&raw))
            .unwrap_or_default();

        build_task_list(&samples, &windows, std::process::id())
    }
}

fn read_uptime_ticks() -> u64 {
    let Ok(raw) = fs::read_to_string("/proc/uptime") else {
        return 1;
    };
    let secs = raw
        .split_whitespace()
        .next()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(1.0);
    (secs * CLK_TCK).max(1.0) as u64
}

/// Vista principal del gestor de tareas flotante sobre Ironbar.
pub(crate) struct ProcessView {
    sampler: ProcessSampler,
    icons: Arc<IconIndex>,
    tasks: Vec<TaskItem>,
    filtered: Vec<usize>,
    filter: TaskFilter,
    sort: TaskSort,
    query: String,
    viewport: ListViewport,
    status_msg: Option<(String, bool, Instant)>,
    theme: GpuiTheme,
    metrics: ProcessMetrics,
    texts: Texts,
    focus_handle: FocusHandle,
}

impl ProcessView {
    fn new(
        icons: Arc<IconIndex>,
        theme: GpuiTheme,
        metrics: ProcessMetrics,
        texts: Texts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        let mut sampler = ProcessSampler::new();
        let tasks = sampler.sample();
        let filter = TaskFilter::Visual;
        let sort = TaskSort::Memory;
        let filtered = filter_and_sort_tasks(&tasks, filter, sort, "");

        cx.spawn(async move |this, cx| {
            let mut first = true;
            loop {
                let delay = if first {
                    first = false;
                    Duration::from_millis(350)
                } else {
                    Duration::from_millis(1800)
                };
                cx.background_executor().timer(delay).await;
                let updated = this.update(cx, |view, cx| {
                    view.refresh(cx);
                });
                if updated.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            sampler,
            icons,
            tasks,
            filtered,
            filter,
            sort,
            query: String::new(),
            viewport: ListViewport::new(),
            status_msg: None,
            theme,
            metrics,
            texts,
            focus_handle,
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let prev_pid = self
            .filtered
            .get(self.viewport.selected())
            .and_then(|&idx| self.tasks.get(idx))
            .map(|t| t.pid);

        self.tasks = self.sampler.sample();
        self.filtered = filter_and_sort_tasks(&self.tasks, self.filter, self.sort, &self.query);

        if let Some(pid) = prev_pid {
            if let Some(pos) = self
                .filtered
                .iter()
                .position(|&idx| self.tasks.get(idx).is_some_and(|t| t.pid == pid))
            {
                self.viewport
                    .select(pos, self.filtered.len(), self.metrics.visible_rows);
            } else {
                self.viewport
                    .clamp(self.filtered.len(), self.metrics.visible_rows);
            }
        } else {
            self.viewport.reset();
        }

        if let Some((_, _, at)) = &self.status_msg
            && at.elapsed() > Duration::from_secs(3)
        {
            self.status_msg = None;
        }
        cx.notify();
    }

    fn refilter(&mut self, cx: &mut Context<Self>) {
        self.filtered = filter_and_sort_tasks(&self.tasks, self.filter, self.sort, &self.query);
        self.viewport.reset();
        cx.notify();
    }

    fn set_filter(&mut self, filter: TaskFilter, cx: &mut Context<Self>) {
        if self.filter != filter {
            self.filter = filter;
            self.refilter(cx);
        }
    }

    fn toggle_sort(&mut self, cx: &mut Context<Self>) {
        self.sort = self.sort.toggle();
        self.refilter(cx);
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self
            .viewport
            .move_selection(delta, self.filtered.len(), self.metrics.visible_rows)
        {
            cx.notify();
        }
    }

    fn kill_task(&mut self, pid: u32, name: String, cx: &mut Context<Self>) {
        let ok = kill_pid(pid).is_ok();
        let pid_s = pid.to_string();
        if ok {
            let msg = self.texts.t_fill(
                "escritorio.procesos_estado_terminado",
                &[("nombre", &name), ("pid", &pid_s)],
            );
            self.status_msg = Some((msg, true, Instant::now()));
            let title = self.texts.t("escritorio.gestor_procesos");
            let summary = self.texts.t("escritorio.proceso_terminado");
            let body = self
                .texts
                .t_fill("escritorio.proceso_terminado_cuerpo", &[("pid", &pid_s)]);
            std::thread::spawn(move || {
                crate::util::notify_send(&title, 2200, &summary, &body);
            });
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(75))
                    .await;
                let _ = this.update(cx, |view, cx| {
                    view.refresh(cx);
                });
            })
            .detach();
        } else {
            let msg = self
                .texts
                .t_fill("escritorio.procesos_estado_error", &[("pid", &pid_s)]);
            self.status_msg = Some((msg, false, Instant::now()));
        }
        cx.notify();
    }

    fn kill_selected(&mut self, cx: &mut Context<Self>) {
        let Some(&task_idx) = self.filtered.get(self.viewport.selected()) else {
            return;
        };
        let Some(task) = self.tasks.get(task_idx) else {
            return;
        };
        let pid = task.pid;
        let name = task.name.clone();
        self.kill_task(pid, name, cx);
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
            let next = if shift {
                self.filter.prev()
            } else {
                self.filter.next()
            };
            self.set_filter(next, cx);
            return;
        }
        if ctrl && key.eq_ignore_ascii_case("s") {
            self.toggle_sort(cx);
            return;
        }
        if key.eq_ignore_ascii_case("enter")
            || key.eq_ignore_ascii_case("return")
            || key.eq_ignore_ascii_case("delete")
        {
            self.kill_selected(cx);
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
            cx.notify();
        }
    }
}

impl Render for ProcessView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let m = self.metrics;
        let t = self.theme;

        let mut n_visual = 0usize;
        let mut n_bg = 0usize;
        let mut total_rss = 0u64;
        for task in &self.tasks {
            total_rss = total_rss.saturating_add(task.rss_kib);
            match task.kind {
                TaskKind::Visual => n_visual += 1,
                TaskKind::Background => n_bg += 1,
            }
        }
        let n_all = n_visual + n_bg;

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
                        .child(self.texts.t("escritorio.procesos_buscar")),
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

        let make_tab = |id: &'static str, label: String, target: TaskFilter, active: bool| {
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

        let sort_label = match self.sort {
            TaskSort::Memory => "RAM ↓",
            TaskSort::Cpu => "CPU ↓",
        };

        let sort_btn = div()
            .id("proc-sort-btn")
            .h_full()
            .px(px(m.inner_pad * 0.8))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(m.radius_control))
            .border_1()
            .bg(t.slot_idle_bg)
            .border_color(t.slot_idle_border)
            .text_size(px(m.font_size_small))
            .font_weight(FontWeight::MEDIUM)
            .text_color(match self.sort {
                TaskSort::Memory => t.ram_text,
                TaskSort::Cpu => t.cpu_text,
            })
            .whitespace_nowrap()
            .hover(move |s| s.bg(t.slot_hover_bg).border_color(t.slot_hover_border))
            .on_click(cx.listener(|view, _ev, _win, cx| {
                view.toggle_sort(cx);
            }))
            .child(sort_label);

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
                "tab-visual",
                self.texts.t_fill(
                    "escritorio.procesos_visuales",
                    &[("total", &n_visual.to_string())],
                ),
                TaskFilter::Visual,
                self.filter == TaskFilter::Visual,
            ))
            .child(make_tab(
                "tab-bg",
                self.texts
                    .t_fill("escritorio.procesos_fondo", &[("total", &n_bg.to_string())]),
                TaskFilter::Background,
                self.filter == TaskFilter::Background,
            ))
            .child(make_tab(
                "tab-all",
                self.texts.t_fill(
                    "escritorio.procesos_todas",
                    &[("total", &n_all.to_string())],
                ),
                TaskFilter::All,
                self.filter == TaskFilter::All,
            ))
            .child(sort_btn);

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
                    .child(self.texts.t("escritorio.procesos_vacio")),
            );
        } else {
            for pos in range {
                let Some(&task_idx) = self.filtered.get(pos) else {
                    continue;
                };
                let Some(task) = self.tasks.get(task_idx) else {
                    continue;
                };
                let is_selected = pos == selected;
                let kill_pid_val = task.pid;
                let kill_name = task.name.clone();

                let icon_visual = match self.icons.resolve(&task.icon_key) {
                    Some(path) => img(path)
                        .w(px(m.icon_size))
                        .h(px(m.icon_size))
                        .rounded(px(m.radius_badge))
                        .object_fit(ObjectFit::Contain)
                        .into_any_element(),
                    None => {
                        let initial = task
                            .name
                            .chars()
                            .next()
                            .map(|c| c.to_uppercase().to_string())
                            .unwrap_or_else(|| "?".to_owned());
                        let (bg, fg) = match task.kind {
                            TaskKind::Visual => (t.visual_badge_bg, t.visual_badge_text),
                            TaskKind::Background => (t.bg_badge_bg, t.bg_badge_text),
                        };
                        div()
                            .w(px(m.icon_size))
                            .h(px(m.icon_size))
                            .rounded(px(m.radius_badge))
                            .bg(bg)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(m.font_size_small))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(fg)
                            .child(initial)
                            .into_any_element()
                    }
                };

                let mut title_line = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .min_w_0()
                    .gap(px(m.row_gap * 1.5))
                    .child(
                        div()
                            .text_size(px(m.font_size_normal))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text)
                            .truncate()
                            .child(task.name.clone()),
                    );

                if let Some(ws) = &task.workspace {
                    title_line = title_line.child(
                        div()
                            .px(px(m.row_pad))
                            .rounded(px(m.radius_badge))
                            .bg(t.visual_badge_bg)
                            .text_size(px(m.font_size_small * 0.9))
                            .text_color(t.visual_badge_text)
                            .whitespace_nowrap()
                            .child(format!("WS {ws}")),
                    );
                } else if task.kind == TaskKind::Background {
                    title_line = title_line.child(
                        div()
                            .px(px(m.row_pad))
                            .rounded(px(m.radius_badge))
                            .bg(t.bg_badge_bg)
                            .text_size(px(m.font_size_small * 0.9))
                            .text_color(t.bg_badge_text)
                            .whitespace_nowrap()
                            .child(self.texts.t("escritorio.procesos_badge_fondo")),
                    );
                }

                if task.process_count > 1 {
                    title_line = title_line.child(
                        div()
                            .px(px(m.row_pad))
                            .rounded(px(m.radius_badge))
                            .bg(t.badge_bg)
                            .text_size(px(m.font_size_small * 0.88))
                            .text_color(t.badge_text)
                            .whitespace_nowrap()
                            .child(self.texts.t_fill(
                                "escritorio.procesos_subprocesos",
                                &[("total", &(task.process_count - 1).to_string())],
                            )),
                    );
                }

                let subtitle_text = format!("{} · PID {}", task.subtitle, task.pid);

                let kill_btn_size = (m.row_height - m.row_pad * 2.0 - 4.0).max(22.0);
                let kill_btn = div()
                    .id(("proc-kill", task.pid))
                    .w(px(kill_btn_size))
                    .h(px(kill_btn_size))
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
                        view.kill_task(kill_pid_val, kill_name.clone(), cx);
                    }))
                    .child("✕");

                let row = div()
                    .id(("proc-row", task.pid))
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
                    .child(icon_visual)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .justify_center()
                            .child(title_line)
                            .child(
                                div()
                                    .text_size(px(m.font_size_small))
                                    .text_color(t.subtext)
                                    .truncate()
                                    .child(subtitle_text),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(m.font_size_small))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(t.ram_text)
                            .whitespace_nowrap()
                            .child(format_memory(task.rss_kib)),
                    )
                    .child(
                        div()
                            .w(px(46.0))
                            .flex()
                            .justify_end()
                            .text_size(px(m.font_size_small))
                            .text_color(t.cpu_text)
                            .whitespace_nowrap()
                            .child(format_cpu(task.cpu_tenths)),
                    )
                    .child(kill_btn);

                list = list.child(row);
            }
        }

        let footer_left = if let Some((msg, is_ok, _)) = &self.status_msg {
            div()
                .text_size(px(m.font_size_small))
                .text_color(if *is_ok { t.cpu_text } else { t.danger_text })
                .truncate()
                .child(msg.clone())
        } else {
            div()
                .text_size(px(m.font_size_small))
                .text_color(t.subtext)
                .truncate()
                .child(self.texts.t_fill(
                    "escritorio.procesos_ram_usuario",
                    &[("ram", &format_memory(total_rss))],
                ))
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
                    .child(self.texts.t("escritorio.procesos_ayuda")),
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
            .id("md-process-root")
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

/// Mata el proceso (SIGKILL, igual que el gestor original).
fn kill_pid(pid: u32) -> Result<(), std::io::Error> {
    let pid = pid.to_string();
    let status = Command::new("kill")
        .args(["-9", pid.as_str()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(format!(
            "no se pudo matar el PID {pid}"
        )))
    }
}
