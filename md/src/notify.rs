//! Subcomando `notify`: servidor de notificaciones, control y centro lateral
//! derecho nativo en GPUI (`Super + N`).

use std::fs;
use std::time::{Duration, Instant, SystemTime};

use clap::Subcommand;
use gpui::{
    AppContext, AsyncApp, Bounds, Context, FocusHandle, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ParentElement, Render, ScrollDelta, ScrollEvent,
    StatefulInteractiveElement, Styled, Window, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, div,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point, px, size,
};
use md_core::{
    ListViewport, Notification, NotifyFilter, NotifyMetrics, PopupMetrics, PopupNotification,
    Urgency, filter_notifications, format_timestamp,
};

use crate::gpui_theme::GpuiTheme;
use crate::i18n::Texts;
use crate::ui_host::{self, HostState};

/// Acciones del subcomando `notify`.
#[derive(Debug, Clone, Subcommand)]
pub enum NotifyCommand {
    /// Servidor residente de notificaciones (lo arranca Hyprland al iniciar).
    Serve,

    /// Historial de notificaciones (ventana lateral derecha en GPUI).
    History,

    /// Activa o desactiva el modo "no molestar".
    Dnd,

    /// Cierra las notificaciones visibles.
    Dismiss,

    /// Cierra una notificación por id.
    Close { id: u32 },

    /// Borra el historial.
    Clear,

    /// Imprime el estado del modo "no molestar" (`dnd` o `normal`).
    Status,
}

/// Despacha el subcomando.
pub fn run(command: NotifyCommand) -> Result<(), Box<dyn std::error::Error>> {
    match command {
        NotifyCommand::Serve => crate::notifd::serve(),
        NotifyCommand::History => ui_host::trigger_or_spawn("notify:toggle", "notify"),
        NotifyCommand::Dnd => dnd(),
        NotifyCommand::Dismiss => dismiss(),
        NotifyCommand::Close { id } => close(id),
        NotifyCommand::Clear => clear(),
        NotifyCommand::Status => status(),
    }
}

/// Llama a un método de la interfaz de control del demonio (sin argumentos).
fn control_call<R>(method: &str) -> Result<R, Box<dyn std::error::Error>>
where
    R: for<'d> zbus::zvariant::DynamicDeserialize<'d>,
{
    let connection = zbus::blocking::Connection::session()?;
    let proxy = zbus::blocking::Proxy::new(
        &connection,
        "org.freedesktop.Notifications",
        "/com/github/MinimalistDots/Notifd",
        "com.github.MinimalistDots.Notifd",
    )?;
    Ok(proxy.call(method, &())?)
}

/// ¿Está activo el modo "no molestar"? (`false` si el demonio no responde).
fn is_dnd() -> bool {
    matches!(control_call::<String>("Status"), Ok(state) if state == "dnd")
}

/// Alterna el modo "no molestar".
fn dnd() -> Result<(), Box<dyn std::error::Error>> {
    let texts = Texts::load();
    let result: String = control_call("ToggleDnd")?;
    if result == "on" {
        let summary = texts.t("escritorio.no_molestar_activado");
        let body = texts.t("escritorio.no_molestar_activado_cuerpo");
        let _ = std::process::Command::new("notify-send")
            .args([
                "-a",
                "Historial",
                "-u",
                "critical",
                "-t",
                "2500",
                &summary,
                &body,
            ])
            .status();
    } else {
        crate::util::notify_send(
            "Historial",
            2500,
            &texts.t("escritorio.no_molestar_desactivado"),
            "",
        );
    }
    Ok(())
}

/// Cierra las notificaciones visibles.
fn dismiss() -> Result<(), Box<dyn std::error::Error>> {
    control_call::<()>("ClearPopups")?;
    Ok(())
}

/// Cierra una notificación por id.
fn close(id: u32) -> Result<(), Box<dyn std::error::Error>> {
    let connection = zbus::blocking::Connection::session()?;
    let proxy = zbus::blocking::Proxy::new(
        &connection,
        "org.freedesktop.Notifications",
        "/com/github/MinimalistDots/Notifd",
        "com.github.MinimalistDots.Notifd",
    )?;
    let _: () = proxy.call("CloseNotification", &(id,))?;
    Ok(())
}

/// Cierra una notificación activa por id (usado por los toasts en GPUI).
pub(crate) fn close_by_id(id: u32) -> Result<(), Box<dyn std::error::Error>> {
    close(id)
}

/// Borra el historial y avisa.
fn clear() -> Result<(), Box<dyn std::error::Error>> {
    let texts = Texts::load();
    crate::notifd::clear_history()?;
    crate::util::notify_send(
        "Historial",
        2500,
        &texts.t("escritorio.historial_borrado"),
        "",
    );
    Ok(())
}

/// Imprime el estado del modo "no molestar".
fn status() -> Result<(), Box<dyn std::error::Error>> {
    let state: String = control_call("Status")?;
    println!("{state}");
    Ok(())
}

fn read_history() -> Vec<Notification> {
    let Some(path) = crate::notifd::history_path() else {
        return Vec::new();
    };
    let Ok(content) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    content
        .lines()
        .filter_map(Notification::from_json_line)
        .collect()
}

fn history_mtime() -> Option<SystemTime> {
    let path = crate::notifd::history_path()?;
    fs::metadata(path)
        .ok()
        .and_then(|meta| meta.modified().ok())
}

/// Abre la ventana lateral derecha de notificaciones dentro del demonio GPUI.
pub(crate) async fn open_window(
    cx: &mut AsyncApp,
    state: &HostState,
) -> Option<WindowHandle<NotifyHistoryView>> {
    let monitor = ui_host::focused_monitor_geometry();
    let (display_id, screen_w, screen_h) =
        cx.update(|cx| ui_host::resolve_target_display(cx, monitor));
    let metrics = NotifyMetrics::from_screen(screen_w, screen_h);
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
        app_id: Some("md.notify_history".to_owned()),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: "md.notify_history".to_owned(),
            layer: Layer::Overlay,
            anchor: Anchor::RIGHT | Anchor::TOP,
            exclusive_zone: None,
            exclusive_edge: None,
            margin: Some((
                px(metrics.top_margin),
                px(metrics.right_margin),
                px(0.0),
                px(0.0),
            )),
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
        }),
        ..Default::default()
    };

    let task = cx.update(|cx| {
        cx.open_window(options, move |window, cx| {
            cx.new(|cx| NotifyHistoryView::new(theme, metrics, texts, window, cx))
        })
    });

    task.await.ok()
}

/// Ventana lateral derecha con historial de notificaciones, filtro, DND y borrado.
pub(crate) struct NotifyHistoryView {
    notifications: Vec<Notification>,
    filtered: Vec<usize>,
    filter: NotifyFilter,
    query: String,
    viewport: ListViewport,
    dnd_active: bool,
    utc_offset: i64,
    last_mtime: Option<SystemTime>,
    confirm_clear: Option<Instant>,
    status_msg: Option<(String, bool, Instant)>,
    theme: GpuiTheme,
    metrics: NotifyMetrics,
    texts: Texts,
    focus_handle: FocusHandle,
}

impl NotifyHistoryView {
    fn new(
        theme: GpuiTheme,
        metrics: NotifyMetrics,
        texts: Texts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        let notifications = read_history();
        let filtered = filter_notifications(&notifications, NotifyFilter::All, "");
        let utc_offset = crate::util::utc_offset_seconds();
        let last_mtime = history_mtime();
        let dnd_active = is_dnd();

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(1200))
                    .await;
                let updated = this.update(cx, |view, cx| {
                    view.poll_updates(cx);
                });
                if updated.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            notifications,
            filtered,
            filter: NotifyFilter::All,
            query: String::new(),
            viewport: ListViewport::new(),
            dnd_active,
            utc_offset,
            last_mtime,
            confirm_clear: None,
            status_msg: None,
            theme,
            metrics,
            texts,
            focus_handle,
        }
    }

    fn poll_updates(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;
        let current_mtime = history_mtime();
        if current_mtime != self.last_mtime {
            self.notifications = read_history();
            self.last_mtime = current_mtime;
            self.filtered = filter_notifications(&self.notifications, self.filter, &self.query);
            self.viewport
                .clamp(self.filtered.len(), self.metrics.visible_cards);
            changed = true;
        }
        let dnd_now = is_dnd();
        if dnd_now != self.dnd_active {
            self.dnd_active = dnd_now;
            changed = true;
        }
        if let Some(at) = self.confirm_clear
            && at.elapsed() > Duration::from_secs(3)
        {
            self.confirm_clear = None;
            changed = true;
        }
        if let Some((_, _, at)) = &self.status_msg
            && at.elapsed() > Duration::from_secs(3)
        {
            self.status_msg = None;
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }

    fn refilter(&mut self, cx: &mut Context<Self>) {
        self.filtered = filter_notifications(&self.notifications, self.filter, &self.query);
        self.viewport.reset();
        cx.notify();
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self
            .viewport
            .move_selection(delta, self.filtered.len(), self.metrics.visible_cards)
        {
            cx.notify();
        }
    }

    fn copy_index(&mut self, pos: usize, cx: &mut Context<Self>) {
        let Some(&idx) = self.filtered.get(pos) else {
            return;
        };
        let Some(notif) = self.notifications.get(idx) else {
            return;
        };
        let text = if notif.body.is_empty() {
            notif.summary.clone()
        } else {
            format!("{}\n{}", notif.summary, notif.body)
        };
        let ok = crate::util::copy_to_clipboard(&text).is_ok();
        let msg = if ok {
            self.texts.t("escritorio.copiado_portapapeles")
        } else {
            "Error".to_owned()
        };
        self.status_msg = Some((msg, ok, Instant::now()));
        cx.notify();
    }

    fn toggle_dnd(&mut self, cx: &mut Context<Self>) {
        if let Ok(result) = control_call::<String>("ToggleDnd") {
            self.dnd_active = result == "on";
            let msg = if self.dnd_active {
                self.texts.t("escritorio.no_molestar_activado")
            } else {
                self.texts.t("escritorio.no_molestar_desactivado")
            };
            self.status_msg = Some((msg, true, Instant::now()));
            cx.notify();
        }
    }

    fn request_clear(&mut self, cx: &mut Context<Self>) {
        if let Some(at) = self.confirm_clear
            && at.elapsed() <= Duration::from_secs(3)
        {
            self.confirm_clear = None;
            if crate::notifd::clear_history().is_ok() {
                self.notifications.clear();
                self.filtered.clear();
                self.viewport.reset();
                self.last_mtime = history_mtime();
                self.status_msg = Some((
                    self.texts.t("escritorio.historial_borrado"),
                    true,
                    Instant::now(),
                ));
            }
            cx.notify();
            return;
        }
        self.confirm_clear = Some(Instant::now());
        cx.notify();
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
                .select(0, self.filtered.len(), self.metrics.visible_cards)
            {
                cx.notify();
            }
            return;
        }
        if key.eq_ignore_ascii_case("end") {
            let last = self.filtered.len().saturating_sub(1);
            if self
                .viewport
                .select(last, self.filtered.len(), self.metrics.visible_cards)
            {
                cx.notify();
            }
            return;
        }
        if key.eq_ignore_ascii_case("tab") {
            self.filter = self.filter.next();
            self.refilter(cx);
            return;
        }
        if ctrl && key.eq_ignore_ascii_case("d") {
            self.toggle_dnd(cx);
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
                    .scroll_lines(-p.y, self.filtered.len(), self.metrics.visible_cards)
            }
            ScrollDelta::Pixels(p) => self.viewport.scroll_pixels(
                -f32::from(p.y),
                (self.metrics.card_height * 0.55).clamp(36.0, 56.0),
                self.filtered.len(),
                self.metrics.visible_cards,
            ),
        };
        if changed {
            cx.notify();
        }
    }
}

impl Render for NotifyHistoryView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let m = self.metrics;
        let t = self.theme;

        let n_all = self.notifications.len();
        let n_crit = self
            .notifications
            .iter()
            .filter(|n| n.urgency.is_critical())
            .count();

        let dnd_label = if self.dnd_active {
            self.texts.t("escritorio.desactivar_no_molestar")
        } else {
            self.texts.t("escritorio.activar_no_molestar")
        };
        let confirming = self
            .confirm_clear
            .is_some_and(|at| at.elapsed() <= Duration::from_secs(3));
        let clear_label = if confirming {
            self.texts.t("escritorio.confirmar_borrar")
        } else {
            self.texts.t("escritorio.borrar_historial")
        };

        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(m.header_height))
            .gap(px(m.card_gap))
            .child(
                div()
                    .text_size(px(m.font_size_title))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.text)
                    .truncate()
                    .child(self.texts.t("escritorio.notificaciones")),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(m.card_gap))
                    .child(
                        div()
                            .id("notif-dnd-btn")
                            .h(px(m.header_height - 4.0))
                            .px(px(m.card_pad + 3.0))
                            .flex()
                            .items_center()
                            .rounded(px(m.radius_control))
                            .border_1()
                            .bg(if self.dnd_active {
                                t.slot_active_bg
                            } else {
                                t.slot_idle_bg
                            })
                            .border_color(if self.dnd_active {
                                t.slot_active_border
                            } else {
                                t.slot_idle_border
                            })
                            .text_size(px(m.font_size_small))
                            .text_color(if self.dnd_active { t.ram_text } else { t.text })
                            .whitespace_nowrap()
                            .hover(move |s| s.bg(t.slot_hover_bg).border_color(t.slot_hover_border))
                            .on_click(cx.listener(|view, _ev, _win, cx| {
                                view.toggle_dnd(cx);
                            }))
                            .child(if self.dnd_active { "DND ON" } else { "DND" }),
                    )
                    .child(
                        div()
                            .id("notif-clear-btn")
                            .h(px(m.header_height - 4.0))
                            .px(px(m.card_pad + 3.0))
                            .flex()
                            .items_center()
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
                            .on_click(cx.listener(|view, _ev, _win, cx| {
                                view.request_clear(cx);
                            }))
                            .child(clear_label),
                    ),
            );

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
                        .child(self.texts.t("escritorio.notif_buscar")),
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

        let make_tab = |id: &'static str, label: String, target: NotifyFilter, active: bool| {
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
                    if view.filter != target {
                        view.filter = target;
                        view.refilter(cx);
                    }
                }))
                .child(label)
        };

        let toolbar = div()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .h(px(m.toolbar_height))
            .gap(px(m.card_gap))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .px(px(m.inner_pad * 0.9))
                    .gap(px(m.card_gap))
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
                "notif-tab-all",
                self.texts
                    .t_fill("escritorio.notif_todas", &[("total", &n_all.to_string())]),
                NotifyFilter::All,
                self.filter == NotifyFilter::All,
            ))
            .child(make_tab(
                "notif-tab-crit",
                self.texts.t_fill(
                    "escritorio.notif_criticas",
                    &[("total", &n_crit.to_string())],
                ),
                NotifyFilter::Critical,
                self.filter == NotifyFilter::Critical,
            ));

        let total_filtered = self.filtered.len();
        let range = self.viewport.visible_range(total_filtered, m.visible_cards);
        let selected = self.viewport.selected();
        let list_h = (m.visible_cards as f32) * m.card_height
            + (m.visible_cards.saturating_sub(1) as f32) * m.card_gap;

        let mut list = div()
            .flex()
            .flex_col()
            .w_full()
            .h(px(list_h))
            .gap(px(m.card_gap));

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
                    .child(self.texts.t("escritorio.notif_vacio")),
            );
        } else {
            for pos in range {
                let Some(&idx) = self.filtered.get(pos) else {
                    continue;
                };
                let Some(notif) = self.notifications.get(idx) else {
                    continue;
                };
                let is_selected = pos == selected;
                let time_label = format_timestamp(notif.time, self.utc_offset);
                let (badge_bg, badge_fg) = match notif.urgency {
                    Urgency::Critical => (t.danger_bg, t.danger_text),
                    Urgency::Normal => (t.visual_badge_bg, t.visual_badge_text),
                    Urgency::Low => (t.slot_idle_bg, t.subtext),
                };

                let card = div()
                    .id(("notif-card", idx))
                    .flex()
                    .flex_col()
                    .justify_between()
                    .w_full()
                    .h(px(m.card_height))
                    .p(px(m.card_pad + 3.0))
                    .rounded(px(m.radius_control))
                    .border_1()
                    .bg(if is_selected {
                        t.slot_active_bg
                    } else {
                        t.slot_idle_bg
                    })
                    .border_color(if is_selected {
                        t.slot_active_border
                    } else if notif.urgency.is_critical() {
                        t.danger_border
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
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .w_full()
                            .gap(px(m.card_gap))
                            .child(
                                div()
                                    .px(px(m.card_pad))
                                    .rounded(px(m.radius_badge))
                                    .bg(badge_bg)
                                    .text_size(px(m.font_size_small * 0.92))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(badge_fg)
                                    .truncate()
                                    .child(notif.app.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(m.font_size_small * 0.92))
                                    .text_color(t.subtext)
                                    .whitespace_nowrap()
                                    .child(time_label),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(m.font_size_normal))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text)
                            .truncate()
                            .child(notif.summary.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(m.font_size_small))
                            .text_color(t.subtext)
                            .truncate()
                            .child(if notif.body.is_empty() {
                                " ".to_owned()
                            } else {
                                notif.body.replace(['\n', '\t'], " ")
                            }),
                    );

                list = list.child(card);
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
                .child(dnd_label)
        };

        let footer = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(m.footer_height))
            .px(px(m.card_pad))
            .gap(px(m.card_gap))
            .child(footer_left)
            .child(
                div()
                    .text_size(px(m.font_size_small * 0.9))
                    .text_color(t.subtext)
                    .whitespace_nowrap()
                    .truncate()
                    .child(self.texts.t("escritorio.notif_ayuda")),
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
            .child(toolbar)
            .child(list)
            .child(footer);

        // Marco exterior concéntrico pegado al lado derecho.
        div()
            .id("md-notify-root")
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

/// Abre la ventana superior derecha de notificaciones flotantes (toasts) en GPUI.
pub(crate) async fn open_popups_window(
    cx: &mut AsyncApp,
    state: &HostState,
    items: Vec<PopupNotification>,
) -> Option<WindowHandle<NotifyPopupsView>> {
    if items.is_empty() {
        return None;
    }

    let monitor = ui_host::focused_monitor_geometry();
    let (display_id, screen_w, screen_h) =
        cx.update(|cx| ui_host::resolve_target_display(cx, monitor));
    let metrics = PopupMetrics::from_screen(screen_w, screen_h);
    let stack_h = metrics.stack_height(&items);
    let theme = state.theme;

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(px(0.0), px(0.0)),
            size: size(px(metrics.window_width), px(stack_h)),
        })),
        titlebar: None,
        focus: false,
        show: true,
        display_id,
        app_id: Some("md.notifications".to_owned()),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: "md.notifications".to_owned(),
            layer: Layer::Overlay,
            anchor: Anchor::TOP | Anchor::RIGHT,
            exclusive_zone: Some(px(0.0)),
            exclusive_edge: None,
            margin: Some((
                px(metrics.top_margin),
                px(metrics.right_margin),
                px(0.0),
                px(0.0),
            )),
            keyboard_interactivity: KeyboardInteractivity::None,
        }),
        ..Default::default()
    };

    let task = cx.update(|cx| {
        cx.open_window(options, move |_window, cx| {
            cx.new(|_cx| NotifyPopupsView::new(items, theme, metrics))
        })
    });

    task.await.ok()
}

/// Pila transparente de notificaciones flotantes (toasts) en la esquina superior derecha.
pub(crate) struct NotifyPopupsView {
    items: Vec<PopupNotification>,
    theme: GpuiTheme,
    metrics: PopupMetrics,
}

impl NotifyPopupsView {
    fn new(items: Vec<PopupNotification>, theme: GpuiTheme, metrics: PopupMetrics) -> Self {
        Self {
            items,
            theme,
            metrics,
        }
    }

    /// Actualiza las notificaciones visibles y redimensiona la superficie LayerShell.
    pub(crate) fn sync_items(
        &mut self,
        items: Vec<PopupNotification>,
        theme: GpuiTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if items.is_empty() {
            self.items.clear();
            window.remove_window();
            return;
        }
        self.items = items;
        self.theme = theme;
        let next_h = self.metrics.stack_height(&self.items);
        window.resize(size(px(self.metrics.window_width), px(next_h)));
        cx.notify();
    }

    fn dismiss_id(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.items.retain(|n| n.id != id);
        std::thread::spawn(move || {
            let _ = close_by_id(id as u32);
        });
        if self.items.is_empty() {
            window.remove_window();
        } else {
            let next_h = self.metrics.stack_height(&self.items);
            window.resize(size(px(self.metrics.window_width), px(next_h)));
            cx.notify();
        }
    }
}

impl Render for NotifyPopupsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let m = self.metrics;
        let t = self.theme;

        let mut stack = div().flex().flex_col().w_full().gap(px(m.toast_gap));

        for n in &self.items {
            let id = n.id;
            let critical = n.is_critical();
            let low = n.urgency == "low";
            let accent_border = if critical {
                t.danger_border
            } else {
                t.inner_border
            };
            let outer_border = t.outer_border;
            let dot_color = if critical {
                t.danger_text
            } else if low {
                t.subtext
            } else {
                t.visual_badge_text
            };
            let app_color = dot_color;

            let mut body_col = div()
                .flex()
                .flex_col()
                .w_full()
                .min_w_0()
                .gap(px(m.content_gap))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .w_full()
                        .min_w_0()
                        .gap(px(6.0))
                        .child(
                            div()
                                .w(px(m.dot_size))
                                .h(px(m.dot_size))
                                .flex_shrink_0()
                                .rounded_full()
                                .bg(dot_color),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(m.font_size_app))
                                .line_height(px(m.line_height_app))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(app_color)
                                .truncate()
                                .child(n.app.clone()),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .text_size(px(m.font_size_summary))
                        .line_height(px(m.line_height_summary))
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text)
                        .child(n.summary.clone()),
                );

            if !n.body.is_empty() {
                body_col = body_col.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .text_size(px(m.font_size_body))
                        .line_height(px(m.line_height_body))
                        .text_color(t.subtext)
                        .child(n.body.clone()),
                );
            }

            if n.progress >= 0 {
                let pct = n.progress.clamp(0, 100) as f32 / 100.0;
                let fill_w = (m.content_width * pct).round();
                body_col = body_col.child(
                    div()
                        .w(px(m.content_width))
                        .h(px(m.progress_height))
                        .rounded(px(2.0))
                        .bg(t.slot_idle_bg)
                        .overflow_hidden()
                        .child(div().w(px(fill_w)).h_full().rounded(px(2.0)).bg(dot_color)),
                );
            }

            let close_btn = div()
                .id(("popup-close", id))
                .absolute()
                .top(px(m.close_inset))
                .right(px(m.close_inset))
                .flex()
                .items_center()
                .justify_center()
                .w(px(m.close_btn_size))
                .h(px(m.close_btn_size))
                .rounded(px(m.radius_badge))
                .border_1()
                .bg(t.slot_idle_bg)
                .border_color(t.slot_idle_border)
                .text_size(px(m.font_size_close))
                .text_color(t.subtext)
                .hover(move |s| {
                    s.bg(t.danger_hover_bg)
                        .border_color(t.danger_border)
                        .text_color(t.danger_text)
                })
                .on_click(cx.listener(move |view, _ev, window, cx| {
                    view.dismiss_id(id, window, cx);
                }))
                .child("✕");

            let inner = div()
                .relative()
                .flex()
                .flex_col()
                .w_full()
                .min_w_0()
                .pt(px(m.inner_pad))
                .pb(px(m.inner_pad))
                .pl(px(m.inner_pad))
                .pr(px(m.content_right_pad))
                .rounded(px(m.radius_inner))
                .bg(t.inner_bg)
                .border_1()
                .border_color(accent_border)
                .child(body_col)
                .child(close_btn);

            let toast = div()
                .id(("popup-card", id))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |view, _ev, window, cx| {
                        view.dismiss_id(id, window, cx);
                    }),
                )
                .w_full()
                .flex_shrink_0()
                .p(px(m.frame_gap))
                .rounded(px(m.radius_outer))
                .bg(t.outer_bg)
                .border_1()
                .border_color(outer_border)
                .child(inner);

            stack = stack.child(toast);
        }

        stack
    }
}
