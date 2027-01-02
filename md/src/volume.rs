//! Subcomando `volume`: control nativo de audio en GPUI (`LayerShell`).
//!
//! Ofrece dos vistas coordinadas por el demonio residente (`crate::ui_host`):
//! 1. **OSD flotante interactivo** (`md volume up/down/mute/mic-*`): píldora
//!    superior centrada sin robar foco, auto-ocultable (salvo bajo el ratón),
//!    con barra arrastrable/clicable, silencio y botón para expandir el mezclador.
//! 2. **Mezclador de audio completo** (`md volume` / `md volume panel` /
//!    `Super + Alt + M`): barras independientes de volumen de salida y ganancia
//!    de micrófono, botones `-`/`+`, silencio, rueda del ratón, control por
//!    teclado y cambio rápido de dispositivos PipeWire (`wpctl set-default`).

use std::process::Command;
use std::sync::OnceLock;
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use clap::ValueEnum;
use gpui::{
    AnyWindowHandle, AppContext, AsyncApp, Bounds, Context, FocusHandle, FontWeight,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseMoveEvent, ParentElement,
    Render, ScrollDelta, ScrollEvent, StatefulInteractiveElement, Styled, Window,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, div,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point, px, size,
};
use md_core::{AudioDevice, OsdMetrics, VolumeState, parse_wpctl_devices};

use crate::gpui_theme::GpuiTheme;
use crate::i18n::Texts;
use crate::ui_host::{self, HostState};

const SLIDER_ZONES: usize = 21; // 0, 5, 10, ..., 100
const OSD_HIDE_MS: u64 = 1600;
const OSD_POLL_MS: u64 = 300;
const SINK_TARGET: &str = "@DEFAULT_AUDIO_SINK@";
const SOURCE_TARGET: &str = "@DEFAULT_AUDIO_SOURCE@";

/// Acción de volumen o micrófono pedida por CLI o atajo de teclado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Action {
    /// Sube el volumen de salida un 5%.
    Up,
    /// Baja el volumen de salida un 5%.
    Down,
    /// Alterna el silencio de la salida.
    Mute,
    /// Sube la ganancia del micrófono un 5%.
    MicUp,
    /// Baja la ganancia del micrófono un 5%.
    MicDown,
    /// Alterna el silencio del micrófono.
    MicMute,
    /// Abre o cierra el mezclador completo (salida + micrófono).
    Panel,
}

/// Canal de audio objetivo (`@DEFAULT_AUDIO_SINK@` o `@DEFAULT_AUDIO_SOURCE@`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AudioChannel {
    Sink,
    Source,
}

impl AudioChannel {
    fn target(self) -> &'static str {
        match self {
            Self::Sink => SINK_TARGET,
            Self::Source => SOURCE_TARGET,
        }
    }

    fn icon(self, state: VolumeState) -> &'static str {
        match self {
            Self::Sink => state.icon(),
            Self::Source => state.mic_icon(),
        }
    }
}

/// Ejecuta la acción de audio y abre/actualiza el OSD o el mezclador en GPUI.
pub fn run(action: Action) -> Result<(), Box<dyn std::error::Error>> {
    match action {
        Action::Panel => ui_host::trigger_or_spawn("volume:toggle", "volume"),
        Action::Up => {
            wpctl(&["set-volume", "-l", "1.0", SINK_TARGET, "5%+"])?;
            ui_host::trigger_or_spawn("osd:sink", "osd:sink")
        }
        Action::Down => {
            wpctl(&["set-volume", SINK_TARGET, "5%-"])?;
            ui_host::trigger_or_spawn("osd:sink", "osd:sink")
        }
        Action::Mute => {
            wpctl(&["set-mute", SINK_TARGET, "toggle"])?;
            ui_host::trigger_or_spawn("osd:sink", "osd:sink")
        }
        Action::MicUp => {
            wpctl(&["set-volume", "-l", "1.0", SOURCE_TARGET, "5%+"])?;
            ui_host::trigger_or_spawn("osd:mic", "osd:mic")
        }
        Action::MicDown => {
            wpctl(&["set-volume", SOURCE_TARGET, "5%-"])?;
            ui_host::trigger_or_spawn("osd:mic", "osd:mic")
        }
        Action::MicMute => {
            wpctl(&["set-mute", SOURCE_TARGET, "toggle"])?;
            ui_host::trigger_or_spawn("osd:mic", "osd:mic")
        }
    }
}

fn wpctl(args: &[&str]) -> Result<(), std::io::Error> {
    let status = Command::new("wpctl").args(args).status()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(format!(
            "wpctl terminó con código {status}"
        )))
    }
}

/// Cola FIFO en segundo plano para ejecutar `wpctl` sin bloquear la UI al arrastrar.
fn dispatch_wpctl(args: Vec<String>) {
    static TX: OnceLock<Sender<Vec<String>>> = OnceLock::new();
    let tx = TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Vec<String>>();
        std::thread::spawn(move || {
            for cmd_args in rx {
                let _ = Command::new("wpctl").args(&cmd_args).status();
            }
        });
        tx
    });
    let _ = tx.send(args);
}

fn read_channel_state(channel: AudioChannel) -> VolumeState {
    let output = Command::new("wpctl")
        .args(["get-volume", channel.target()])
        .output()
        .ok();
    let Some(output) = output.filter(|o| o.status.success()) else {
        return VolumeState {
            muted: false,
            level: 0,
        };
    };
    let text = String::from_utf8(output.stdout).unwrap_or_default();
    VolumeState::parse_wpctl(&text).unwrap_or(VolumeState {
        muted: false,
        level: 0,
    })
}

fn read_devices() -> (Vec<AudioDevice>, Vec<AudioDevice>) {
    let output = Command::new("wpctl").arg("status").output().ok();
    let Some(output) = output.filter(|o| o.status.success()) else {
        return (Vec::new(), Vec::new());
    };
    let text = String::from_utf8(output.stdout).unwrap_or_default();
    parse_wpctl_devices(&text)
}

fn set_channel_percent(channel: AudioChannel, percent: u8) -> VolumeState {
    let clamped = percent.min(100);
    let val = format!("{clamped}%");
    dispatch_wpctl(vec![
        "set-volume".to_owned(),
        "-l".to_owned(),
        "1.0".to_owned(),
        channel.target().to_owned(),
        val,
    ]);
    VolumeState {
        muted: false,
        level: clamped,
    }
}

fn toggle_channel_mute(channel: AudioChannel, current: VolumeState) -> VolumeState {
    dispatch_wpctl(vec![
        "set-mute".to_owned(),
        channel.target().to_owned(),
        "toggle".to_owned(),
    ]);
    VolumeState {
        muted: !current.muted,
        level: current.level,
    }
}

fn step_channel(channel: AudioChannel, current: VolumeState, delta: i16) -> VolumeState {
    let next = (i16::from(current.level) + delta).clamp(0, 100) as u8;
    let val = format!("{next}%");
    dispatch_wpctl(vec![
        "set-volume".to_owned(),
        "-l".to_owned(),
        "1.0".to_owned(),
        channel.target().to_owned(),
        val,
    ]);
    VolumeState {
        muted: current.muted,
        level: next,
    }
}

fn build_slider<V: 'static, T: Fn(&mut V, u8, &mut Context<V>) + Clone + 'static>(
    id_prefix: &'static str,
    width: f32,
    height: f32,
    state: VolumeState,
    t: GpuiTheme,
    on_set: T,
    cx: &mut Context<V>,
) -> impl IntoElement + use<V, T> {
    let fill_w = ((f32::from(state.level.min(100)) / 100.0) * width).round();
    let thumb_size = (height + 4.0).round();
    let thumb_left = (fill_w - thumb_size * 0.5).clamp(0.0, (width - thumb_size).max(0.0));
    let fill_color = if state.muted {
        t.danger_text
    } else {
        t.slot_hover_border
    };

    let mut hit_row = div()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .flex()
        .flex_row()
        .w(px(width))
        .h(px(thumb_size));

    for zone in 0..SLIDER_ZONES {
        let pct = (zone * 5) as u8;
        let on_down = on_set.clone();
        let on_move = on_set.clone();
        hit_row = hit_row.child(
            div()
                .id((id_prefix, zone))
                .flex_1()
                .h_full()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |view, _ev, _win, cx| {
                        on_down(view, pct, cx);
                    }),
                )
                .on_mouse_move(cx.listener(move |view, ev: &MouseMoveEvent, _win, cx| {
                    if ev.pressed_button == Some(MouseButton::Left) {
                        on_move(view, pct, cx);
                    }
                })),
        );
    }

    div()
        .relative()
        .flex()
        .items_center()
        .w(px(width))
        .h(px(thumb_size))
        .flex_shrink_0()
        .child(
            div()
                .relative()
                .w(px(width))
                .h(px(height))
                .rounded_full()
                .bg(t.slot_idle_bg)
                .border_1()
                .border_color(t.slot_idle_border)
                .overflow_hidden()
                .child(div().w(px(fill_w)).h_full().rounded_full().bg(fill_color)),
        )
        .child(
            div()
                .absolute()
                .top(px(0.0))
                .left(px(thumb_left))
                .w(px(thumb_size))
                .h(px(thumb_size))
                .rounded_full()
                .bg(t.text)
                .border_1()
                .border_color(fill_color),
        )
        .child(hit_row)
}

/// Abre la píldora OSD flotante superior centrada (sin robar foco).
pub(crate) async fn open_osd_window(
    cx: &mut AsyncApp,
    state: &HostState,
    channel: AudioChannel,
) -> Option<WindowHandle<OsdView>> {
    let monitor = ui_host::focused_monitor_geometry();
    let (display_id, screen_w, screen_h) =
        cx.update(|cx| ui_host::resolve_target_display(cx, monitor));
    let metrics = OsdMetrics::from_screen(screen_w, screen_h);
    let theme = state.theme;
    let texts = state.texts.clone();

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(px(0.0), px(0.0)),
            size: size(px(metrics.osd_width), px(metrics.osd_height)),
        })),
        titlebar: None,
        focus: false,
        show: true,
        display_id,
        app_id: Some("md.osd".to_owned()),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: "md.osd".to_owned(),
            layer: Layer::Overlay,
            anchor: Anchor::TOP,
            exclusive_zone: Some(px(0.0)),
            exclusive_edge: None,
            margin: Some((px(metrics.top_margin), px(0.0), px(0.0), px(0.0))),
            keyboard_interactivity: KeyboardInteractivity::None,
        }),
        ..Default::default()
    };

    let task = cx.update(|cx| {
        cx.open_window(options, move |window, cx| {
            cx.new(|cx| OsdView::new(channel, theme, metrics, texts, window, cx))
        })
    });

    task.await.ok()
}

/// Píldora OSD compacta e interactiva que se auto-oculta tras inactividad.
pub(crate) struct OsdView {
    channel: AudioChannel,
    state: VolumeState,
    hovered: bool,
    generation: u64,
    handle: AnyWindowHandle,
    theme: GpuiTheme,
    metrics: OsdMetrics,
    texts: Texts,
}

impl OsdView {
    fn new(
        channel: AudioChannel,
        theme: GpuiTheme,
        metrics: OsdMetrics,
        texts: Texts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = Self {
            channel,
            state: read_channel_state(channel),
            hovered: false,
            generation: 0,
            handle: window.window_handle(),
            theme,
            metrics,
            texts,
        };
        view.schedule_hide(cx);
        view
    }

    pub(crate) fn refresh_from_system(&mut self, channel: AudioChannel, cx: &mut Context<Self>) {
        self.channel = channel;
        self.state = read_channel_state(channel);
        self.schedule_hide(cx);
        cx.notify();
    }

    fn schedule_hide(&mut self, cx: &mut Context<Self>) {
        self.generation = self.generation.wrapping_add(1);
        let target_gen = self.generation;
        let handle = self.handle;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(OSD_HIDE_MS))
                .await;
            loop {
                let keep_waiting = this
                    .update(cx, |view, _cx| {
                        if view.generation != target_gen {
                            return Some(false);
                        }
                        if view.hovered {
                            return Some(true);
                        }
                        None
                    })
                    .ok()
                    .flatten();
                match keep_waiting {
                    Some(true) => {
                        cx.background_executor()
                            .timer(Duration::from_millis(OSD_POLL_MS))
                            .await;
                    }
                    Some(false) => return,
                    None => {
                        let _ = handle.update(cx, |_, window, _| window.remove_window());
                        return;
                    }
                }
            }
        })
        .detach();
    }

    fn set_level(&mut self, percent: u8, cx: &mut Context<Self>) {
        self.state = set_channel_percent(self.channel, percent);
        self.schedule_hide(cx);
        cx.notify();
    }

    fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        self.state = toggle_channel_mute(self.channel, self.state);
        self.schedule_hide(cx);
        cx.notify();
    }

    fn on_scroll(&mut self, event: &ScrollEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let dir = match event.delta {
            ScrollDelta::Lines(p) => {
                if p.y > 0.0 {
                    5
                } else if p.y < 0.0 {
                    -5
                } else {
                    0
                }
            }
            ScrollDelta::Pixels(p) => {
                let y = f32::from(p.y);
                if y > 4.0 {
                    5
                } else if y < -4.0 {
                    -5
                } else {
                    0
                }
            }
        };
        if dir != 0 {
            self.state = step_channel(self.channel, self.state, dir);
            self.schedule_hide(cx);
            cx.notify();
        }
    }
}

impl Render for OsdView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let m = self.metrics;
        let t = self.theme;
        let icon = self.channel.icon(self.state);
        let pct_label = if self.state.muted {
            self.texts.t("escritorio.vol_silenciado")
        } else {
            format!("{}%", self.state.level)
        };

        let mute_btn = div()
            .id("osd-mute-btn")
            .flex()
            .items_center()
            .justify_center()
            .w(px(m.osd_btn_size))
            .h(px(m.osd_btn_size))
            .flex_shrink_0()
            .rounded(px(m.radius_badge))
            .border_1()
            .bg(if self.state.muted {
                t.danger_bg
            } else {
                t.slot_idle_bg
            })
            .border_color(if self.state.muted {
                t.danger_border
            } else {
                t.slot_idle_border
            })
            .text_size(px(m.font_size_title))
            .text_color(if self.state.muted {
                t.danger_text
            } else {
                t.text
            })
            .hover(move |s| s.bg(t.slot_hover_bg).border_color(t.slot_hover_border))
            .on_click(cx.listener(|view, _ev, _win, cx| {
                view.toggle_mute(cx);
            }))
            .child(icon);

        let slider = build_slider(
            "osd-bar-zone",
            m.osd_bar_width,
            m.bar_height,
            self.state,
            t,
            |view: &mut Self, pct, cx| view.set_level(pct, cx),
            cx,
        );

        let expand_btn = div()
            .id("osd-expand-btn")
            .flex()
            .items_center()
            .justify_center()
            .w(px(m.osd_btn_size))
            .h(px(m.osd_btn_size))
            .flex_shrink_0()
            .rounded(px(m.radius_badge))
            .border_1()
            .bg(t.slot_idle_bg)
            .border_color(t.slot_idle_border)
            .text_size(px(m.font_size_normal))
            .text_color(t.text)
            .hover(move |s| s.bg(t.slot_hover_bg).border_color(t.slot_hover_border))
            .on_click(cx.listener(|_view, _ev, window, _cx| {
                window.remove_window();
                std::thread::spawn(|| {
                    let _ = ui_host::trigger_or_spawn("volume:open", "volume");
                });
            }))
            .child("🎚");

        let inner = div()
            .flex()
            .flex_row()
            .items_center()
            .size_full()
            .min_w_0()
            .px(px(m.inner_pad))
            .gap(px(m.row_gap))
            .rounded(px(m.radius_inner))
            .border_1()
            .bg(t.inner_bg)
            .border_color(if self.state.muted {
                t.danger_border
            } else {
                t.inner_border
            })
            .child(mute_btn)
            .child(slider)
            .child(
                div()
                    .w(px(m.pct_label_width))
                    .flex_shrink_0()
                    .text_size(px(m.font_size_small))
                    .font_weight(FontWeight::BOLD)
                    .text_color(if self.state.muted {
                        t.danger_text
                    } else {
                        t.text
                    })
                    .truncate()
                    .child(pct_label),
            )
            .child(expand_btn);

        div()
            .id("osd-outer-frame")
            .on_hover(cx.listener(|view, hovered: &bool, _win, cx| {
                view.hovered = *hovered;
                if !*hovered {
                    view.schedule_hide(cx);
                }
            }))
            .on_scroll(cx.listener(Self::on_scroll))
            .flex()
            .size_full()
            .p(px(m.frame_gap))
            .rounded(px(m.radius_outer))
            .border_1()
            .bg(t.outer_bg)
            .border_color(t.outer_border)
            .child(inner)
    }
}

/// Abre el panel interactivo completo de audio (salida + micrófono + dispositivos).
pub(crate) async fn open_panel_window(
    cx: &mut AsyncApp,
    state: &HostState,
) -> Option<WindowHandle<VolumePanelView>> {
    let monitor = ui_host::focused_monitor_geometry();
    let (display_id, screen_w, screen_h) =
        cx.update(|cx| ui_host::resolve_target_display(cx, monitor));
    let metrics = OsdMetrics::from_screen(screen_w, screen_h);
    let (sinks, sources) = read_devices();
    let panel_height = metrics.panel_height_for(sinks.len(), sources.len());
    let theme = state.theme;
    let texts = state.texts.clone();

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(px(0.0), px(0.0)),
            size: size(px(metrics.panel_width), px(panel_height)),
        })),
        titlebar: None,
        focus: true,
        show: true,
        display_id,
        app_id: Some("md.volume".to_owned()),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: "md.volume".to_owned(),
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
            cx.new(|cx| VolumePanelView::new(sinks, sources, theme, metrics, texts, window, cx))
        })
    });

    task.await.ok()
}

/// Panel mezclador de audio con salida, micrófono y selección rápida de dispositivos.
pub(crate) struct VolumePanelView {
    sink: VolumeState,
    source: VolumeState,
    sinks: Vec<AudioDevice>,
    sources: Vec<AudioDevice>,
    focused: AudioChannel,
    theme: GpuiTheme,
    metrics: OsdMetrics,
    texts: Texts,
    focus_handle: FocusHandle,
}

impl VolumePanelView {
    fn new(
        sinks: Vec<AudioDevice>,
        sources: Vec<AudioDevice>,
        theme: GpuiTheme,
        metrics: OsdMetrics,
        texts: Texts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        Self {
            sink: read_channel_state(AudioChannel::Sink),
            source: read_channel_state(AudioChannel::Source),
            sinks,
            sources,
            focused: AudioChannel::Sink,
            theme,
            metrics,
            texts,
            focus_handle,
        }
    }

    pub(crate) fn refresh_from_system(&mut self, cx: &mut Context<Self>) {
        self.sink = read_channel_state(AudioChannel::Sink);
        self.source = read_channel_state(AudioChannel::Source);
        let (sinks, sources) = read_devices();
        self.sinks = sinks;
        self.sources = sources;
        cx.notify();
    }

    fn channel_state_mut(&mut self, channel: AudioChannel) -> &mut VolumeState {
        match channel {
            AudioChannel::Sink => &mut self.sink,
            AudioChannel::Source => &mut self.source,
        }
    }

    fn active_device_name(&self, channel: AudioChannel) -> String {
        let list = match channel {
            AudioChannel::Sink => &self.sinks,
            AudioChannel::Source => &self.sources,
        };
        list.iter()
            .find(|d| d.is_default)
            .or_else(|| list.first())
            .map(|d| d.name.clone())
            .unwrap_or_default()
    }

    fn set_level(&mut self, channel: AudioChannel, percent: u8, cx: &mut Context<Self>) {
        self.focused = channel;
        *self.channel_state_mut(channel) = set_channel_percent(channel, percent);
        cx.notify();
    }

    fn adjust(&mut self, channel: AudioChannel, delta: i16, cx: &mut Context<Self>) {
        self.focused = channel;
        let current = *self.channel_state_mut(channel);
        *self.channel_state_mut(channel) = step_channel(channel, current, delta);
        cx.notify();
    }

    fn toggle_mute(&mut self, channel: AudioChannel, cx: &mut Context<Self>) {
        self.focused = channel;
        let current = *self.channel_state_mut(channel);
        *self.channel_state_mut(channel) = toggle_channel_mute(channel, current);
        cx.notify();
    }

    fn select_device(&mut self, channel: AudioChannel, id: u32, cx: &mut Context<Self>) {
        dispatch_wpctl(vec!["set-default".to_owned(), id.to_string()]);
        let list = match channel {
            AudioChannel::Sink => &mut self.sinks,
            AudioChannel::Source => &mut self.sources,
        };
        for dev in list {
            dev.is_default = dev.id == id;
        }
        let target_channel = channel;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(120))
                .await;
            let _ = this.update(cx, |view, cx| {
                *view.channel_state_mut(target_channel) = read_channel_state(target_channel);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let shift = event.keystroke.modifiers.shift;
        let step = if shift { 1 } else { 5 };

        if key.eq_ignore_ascii_case("escape") {
            window.remove_window();
            return;
        }
        if key.eq_ignore_ascii_case("tab")
            || key.eq_ignore_ascii_case("up")
            || key.eq_ignore_ascii_case("down")
        {
            self.focused = match self.focused {
                AudioChannel::Sink => AudioChannel::Source,
                AudioChannel::Source => AudioChannel::Sink,
            };
            cx.notify();
            return;
        }
        if key.eq_ignore_ascii_case("left") {
            self.adjust(self.focused, -step, cx);
            return;
        }
        if key.eq_ignore_ascii_case("right") {
            self.adjust(self.focused, step, cx);
            return;
        }
        if key.eq_ignore_ascii_case("m") {
            self.toggle_mute(self.focused, cx);
            return;
        }
        if key.eq_ignore_ascii_case("home") {
            self.set_level(self.focused, 0, cx);
            return;
        }
        if key.eq_ignore_ascii_case("end") {
            self.set_level(self.focused, 100, cx);
        }
    }

    fn render_channel_card(
        &self,
        channel: AudioChannel,
        id_prefix: &'static str,
        title: String,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let m = self.metrics;
        let t = self.theme;
        let state = match channel {
            AudioChannel::Sink => self.sink,
            AudioChannel::Source => self.source,
        };
        let is_focused = self.focused == channel;
        let icon = channel.icon(state);
        let device_name = self.active_device_name(channel);
        let pct_label = if state.muted {
            self.texts.t("escritorio.vol_silenciado")
        } else {
            format!("{}%", state.level)
        };

        let slider_id = match channel {
            AudioChannel::Sink => "vol-sink-zone",
            AudioChannel::Source => "vol-source-zone",
        };

        let mute_btn = div()
            .id((id_prefix, 1_usize))
            .flex()
            .items_center()
            .justify_center()
            .w(px(m.step_btn_size + 6.0))
            .h(px(m.step_btn_size + 6.0))
            .flex_shrink_0()
            .rounded(px(m.radius_badge))
            .border_1()
            .bg(if state.muted { t.danger_bg } else { t.badge_bg })
            .border_color(if state.muted {
                t.danger_border
            } else {
                t.slot_idle_border
            })
            .text_size(px(m.font_size_title))
            .text_color(if state.muted {
                t.danger_text
            } else {
                t.badge_text
            })
            .hover(move |s| s.bg(t.slot_hover_bg).border_color(t.slot_hover_border))
            .on_click(cx.listener(move |view, _ev, _win, cx| {
                view.toggle_mute(channel, cx);
            }))
            .child(icon);

        let minus_btn = div()
            .id((id_prefix, 2_usize))
            .flex()
            .items_center()
            .justify_center()
            .w(px(m.step_btn_size))
            .h(px(m.step_btn_size))
            .flex_shrink_0()
            .rounded(px(m.radius_badge))
            .border_1()
            .bg(t.slot_idle_bg)
            .border_color(t.slot_idle_border)
            .text_size(px(m.font_size_normal))
            .font_weight(FontWeight::BOLD)
            .text_color(t.text)
            .hover(move |s| s.bg(t.slot_hover_bg).border_color(t.slot_hover_border))
            .on_click(cx.listener(move |view, _ev, _win, cx| {
                view.adjust(channel, -5, cx);
            }))
            .child("−");

        let plus_btn = div()
            .id((id_prefix, 3_usize))
            .flex()
            .items_center()
            .justify_center()
            .w(px(m.step_btn_size))
            .h(px(m.step_btn_size))
            .flex_shrink_0()
            .rounded(px(m.radius_badge))
            .border_1()
            .bg(t.slot_idle_bg)
            .border_color(t.slot_idle_border)
            .text_size(px(m.font_size_normal))
            .font_weight(FontWeight::BOLD)
            .text_color(t.text)
            .hover(move |s| s.bg(t.slot_hover_bg).border_color(t.slot_hover_border))
            .on_click(cx.listener(move |view, _ev, _win, cx| {
                view.adjust(channel, 5, cx);
            }))
            .child("+");

        let slider = build_slider(
            slider_id,
            m.panel_bar_width,
            m.bar_height,
            state,
            t,
            move |view: &mut Self, pct, cx| view.set_level(channel, pct, cx),
            cx,
        );

        div()
            .id((id_prefix, 0_usize))
            .on_scroll(cx.listener(move |view, event: &ScrollEvent, _win, cx| {
                let dir = match event.delta {
                    ScrollDelta::Lines(p) => {
                        if p.y > 0.0 {
                            5
                        } else if p.y < 0.0 {
                            -5
                        } else {
                            0
                        }
                    }
                    ScrollDelta::Pixels(p) => {
                        let y = f32::from(p.y);
                        if y > 4.0 {
                            5
                        } else if y < -4.0 {
                            -5
                        } else {
                            0
                        }
                    }
                };
                if dir != 0 {
                    view.adjust(channel, dir, cx);
                }
            }))
            .on_click(cx.listener(move |view, _ev, _win, cx| {
                if view.focused != channel {
                    view.focused = channel;
                    cx.notify();
                }
            }))
            .flex()
            .flex_col()
            .justify_between()
            .w_full()
            .h(px(m.channel_card_height))
            .flex_shrink_0()
            .px(px(m.card_pad * 1.4))
            .py(px(m.card_pad * 1.3))
            .gap(px(m.row_gap))
            .rounded(px(m.radius_control))
            .border_1()
            .bg(if is_focused {
                t.slot_active_bg
            } else {
                t.slot_idle_bg
            })
            .border_color(if is_focused {
                t.slot_active_border
            } else {
                t.slot_idle_border
            })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .min_w_0()
                    .gap(px(m.row_gap * 1.4))
                    .child(mute_btn)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .child(
                                div()
                                    .text_size(px(m.font_size_normal))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text)
                                    .truncate()
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_size(px(m.font_size_small * 0.92))
                                    .text_color(t.subtext)
                                    .truncate()
                                    .child(device_name),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .px(px(m.card_pad * 1.3))
                            .py(px(m.card_pad * 0.45))
                            .rounded(px(m.radius_badge))
                            .bg(if state.muted {
                                t.danger_bg
                            } else {
                                t.visual_badge_bg
                            })
                            .text_size(px(m.font_size_small))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if state.muted {
                                t.danger_text
                            } else {
                                t.visual_badge_text
                            })
                            .whitespace_nowrap()
                            .child(pct_label),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .gap(px(m.row_gap))
                    .child(minus_btn)
                    .child(slider)
                    .child(plus_btn),
            )
    }

    fn render_devices_section(
        &self,
        channel: AudioChannel,
        id_prefix: &'static str,
        title: String,
        devices: &[AudioDevice],
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let m = self.metrics;
        let t = self.theme;
        let mut section = div()
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .gap(px(m.row_gap))
            .child(
                div()
                    .w_full()
                    .h(px(m.device_header_height))
                    .px(px(m.card_pad * 0.6))
                    .text_size(px(m.font_size_small))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.subtext)
                    .truncate()
                    .child(title),
            );

        for (i, dev) in devices.iter().take(3).enumerate() {
            let dev_id = dev.id;
            let active = dev.is_default;
            section = section.child(
                div()
                    .id((id_prefix, i))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .h(px(m.device_row_height))
                    .px(px(m.card_pad * 1.4))
                    .gap(px(m.row_gap))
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
                        view.select_device(channel, dev_id, cx);
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(m.font_size_small))
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if active { t.text } else { t.subtext })
                            .truncate()
                            .child(dev.name.clone()),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(m.font_size_small))
                            .text_color(if active { t.cpu_text } else { t.subtext })
                            .child(if active { "●" } else { "○" }),
                    ),
            );
        }

        section
    }
}

impl Render for VolumePanelView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let m = self.metrics;
        let t = self.theme;

        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(m.header_height))
            .gap(px(m.row_gap))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(m.font_size_title))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.text)
                    .truncate()
                    .child(format!("🎚️ {}", self.texts.t("escritorio.vol_titulo"))),
            )
            .child(
                div()
                    .id("vol-close-btn")
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .w(px(m.header_height))
                    .h(px(m.header_height))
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
            );

        let mut inner = div()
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
            .child(header)
            .child(self.render_channel_card(
                AudioChannel::Sink,
                "vol-sink-card",
                self.texts.t("escritorio.vol_salida"),
                cx,
            ))
            .child(self.render_channel_card(
                AudioChannel::Source,
                "vol-source-card",
                self.texts.t("escritorio.vol_microfono"),
                cx,
            ));

        if self.sinks.len() > 1 {
            inner = inner.child(self.render_devices_section(
                AudioChannel::Sink,
                "vol-sink-dev",
                self.texts.t("escritorio.vol_dispositivos_salida"),
                &self.sinks,
                cx,
            ));
        }

        if self.sources.len() > 1 {
            inner = inner.child(self.render_devices_section(
                AudioChannel::Source,
                "vol-source-dev",
                self.texts.t("escritorio.vol_dispositivos_entrada"),
                &self.sources,
                cx,
            ));
        }

        inner = inner.child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .w_full()
                .h(px(m.footer_height))
                .text_size(px(m.font_size_small))
                .text_color(t.subtext)
                .truncate()
                .child(self.texts.t("escritorio.vol_ayuda")),
        );

        div()
            .id("volume-panel-outer")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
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
            .child(inner)
    }
}
