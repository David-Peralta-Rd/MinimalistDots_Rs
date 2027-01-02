//! Vista lateral izquierda nativa en GPUI para el instalador y gestor de LLM
//! (`Super + Alt + Shift + L`).

use std::time::Duration;

use gpui::{
    AppContext, AsyncApp, Bounds, Context, FocusHandle, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ParentElement, Render, ScrollDelta, ScrollEvent,
    StatefulInteractiveElement, Styled, Window, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, div,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point, px, size,
};
use md_core::{
    AiCatalogItem, AiCategoryFilter, AiPanelMetrics, CAT_CODE, CAT_FIM, CAT_GEN, CAT_LIGHT,
    CAT_THINK, ListViewport, filter_ai_catalog, friendly_name, gib,
};

use crate::ai::{self, AiRuntimeStatus};
use crate::gpui_theme::GpuiTheme;
use crate::i18n::Texts;
use crate::ui_host::{self, HostState};

/// Abre la ventana lateral izquierda de gestión/instalación de LLM.
pub(crate) async fn open_window(
    cx: &mut AsyncApp,
    state: &HostState,
) -> Option<WindowHandle<AiView>> {
    let monitor = ui_host::focused_monitor_geometry();
    let (display_id, screen_w, screen_h) =
        cx.update(|cx| ui_host::resolve_target_display(cx, monitor));
    let metrics = AiPanelMetrics::from_screen(screen_w, screen_h);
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
        app_id: Some("md.ai".to_owned()),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: "md.ai".to_owned(),
            layer: Layer::Overlay,
            anchor: Anchor::LEFT | Anchor::TOP,
            exclusive_zone: None,
            exclusive_edge: None,
            margin: Some((
                px(metrics.top_margin),
                px(0.0),
                px(0.0),
                px(metrics.left_margin),
            )),
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
        }),
        ..Default::default()
    };

    let task = cx.update(|cx| {
        cx.open_window(options, move |window, cx| {
            cx.new(|cx| AiView::new(theme, metrics, texts, window, cx))
        })
    });

    task.await.ok()
}

/// Panel izquierdo de alta legibilidad para instalar, elegir e iniciar LLMs.
pub(crate) struct AiView {
    catalog: Vec<AiCatalogItem>,
    filtered: Vec<usize>,
    category: AiCategoryFilter,
    query: String,
    viewport: ListViewport,
    chat_ref: String,
    fim_ref: String,
    ctx_size: u32,
    status: AiRuntimeStatus,
    theme: GpuiTheme,
    metrics: AiPanelMetrics,
    texts: Texts,
    focus_handle: FocusHandle,
}

impl AiView {
    fn new(
        theme: GpuiTheme,
        metrics: AiPanelMetrics,
        texts: Texts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        let catalog = ai::build_catalog(&texts);
        let filtered = filter_ai_catalog(&catalog, &AiCategoryFilter::All, "");
        let (chat_ref, fim_ref, ctx_size) = ai::read_saved_selection();
        let status = ai::runtime_status();

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(1000))
                    .await;
                let updated = this.update(cx, |view, cx| {
                    view.poll_status(cx);
                });
                if updated.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            catalog,
            filtered,
            category: AiCategoryFilter::All,
            query: String::new(),
            viewport: ListViewport::new(),
            chat_ref,
            fim_ref,
            ctx_size,
            status,
            theme,
            metrics,
            texts,
            focus_handle,
        }
    }

    fn poll_status(&mut self, cx: &mut Context<Self>) {
        let was_downloading = self.status.downloading.is_some();
        self.status = ai::runtime_status();
        let is_downloading = self.status.downloading.is_some();
        if was_downloading && !is_downloading {
            self.catalog = ai::build_catalog(&self.texts);
            self.filtered = filter_ai_catalog(&self.catalog, &self.category, &self.query);
            self.viewport
                .clamp(self.filtered.len(), self.metrics.visible_cards);
        }
        cx.notify();
    }

    fn refilter(&mut self, cx: &mut Context<Self>) {
        self.filtered = filter_ai_catalog(&self.catalog, &self.category, &self.query);
        self.viewport.reset();
        cx.notify();
    }

    fn set_category(&mut self, category: AiCategoryFilter, cx: &mut Context<Self>) {
        if self.category != category {
            self.category = category;
            self.refilter(cx);
        }
    }

    fn cycle_category(&mut self, forward: bool, cx: &mut Context<Self>) {
        let cats = category_list();
        let pos = cats.iter().position(|c| c == &self.category).unwrap_or(0);
        let next = if forward {
            (pos + 1) % cats.len()
        } else if pos == 0 {
            cats.len() - 1
        } else {
            pos - 1
        };
        if let Some(target) = cats.get(next).cloned() {
            self.set_category(target, cx);
        }
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self
            .viewport
            .move_selection(delta, self.filtered.len(), self.metrics.visible_cards)
        {
            cx.notify();
        }
    }

    fn activate_item(&mut self, idx: usize, cx: &mut Context<Self>) {
        let Some(item) = self.catalog.get(idx) else {
            return;
        };
        if !item.downloaded {
            ai::spawn_install_model(self.texts.clone(), item.reference.clone());
            self.status = ai::runtime_status();
            cx.notify();
            return;
        }
        if item.is_fim {
            self.fim_ref = item.reference.clone();
        } else {
            self.chat_ref = item.reference.clone();
        }
        ai::save_selection(&self.chat_ref, &self.fim_ref, self.ctx_size);
        cx.notify();
    }

    fn toggle_servers(&mut self, cx: &mut Context<Self>) {
        if self.status.chat_running || self.status.fim_running {
            ai::spawn_stop_servers(self.texts.clone());
        } else {
            ai::spawn_start_servers(
                self.texts.clone(),
                self.chat_ref.clone(),
                self.fim_ref.clone(),
                self.ctx_size,
            );
        }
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
        if key.eq_ignore_ascii_case("tab") {
            self.cycle_category(!shift, cx);
            return;
        }
        if ctrl && (key.eq_ignore_ascii_case("enter") || key.eq_ignore_ascii_case("return")) {
            self.toggle_servers(cx);
            return;
        }
        if key.eq_ignore_ascii_case("enter") || key.eq_ignore_ascii_case("return") {
            if let Some(&idx) = self.filtered.get(self.viewport.selected()) {
                self.activate_item(idx, cx);
            }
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

fn category_list() -> Vec<AiCategoryFilter> {
    vec![
        AiCategoryFilter::All,
        AiCategoryFilter::Downloaded,
        AiCategoryFilter::Category(CAT_CODE.to_owned()),
        AiCategoryFilter::Category(CAT_THINK.to_owned()),
        AiCategoryFilter::Category(CAT_GEN.to_owned()),
        AiCategoryFilter::Category(CAT_LIGHT.to_owned()),
        AiCategoryFilter::Category(CAT_FIM.to_owned()),
    ]
}

fn short_category_label(cat: &AiCategoryFilter, texts: &Texts) -> String {
    match cat {
        AiCategoryFilter::All => texts.t("escritorio.emoji_cat_all"),
        AiCategoryFilter::Downloaded => texts.t("escritorio.ai_panel_cat_instalados"),
        AiCategoryFilter::Category(name) if name == CAT_THINK => {
            texts.t("escritorio.ai_panel_cat_razonamiento")
        }
        AiCategoryFilter::Category(name) if name == CAT_GEN => {
            texts.t("escritorio.ai_panel_cat_general")
        }
        AiCategoryFilter::Category(name) if name == CAT_LIGHT => {
            texts.t("escritorio.ai_panel_cat_ligeros")
        }
        AiCategoryFilter::Category(name) if name == CAT_FIM => {
            texts.t("escritorio.ai_panel_cat_fim")
        }
        AiCategoryFilter::Category(name) if name == CAT_CODE => {
            texts.t("escritorio.ai_panel_cat_codigo")
        }
        AiCategoryFilter::Category(name) => name.clone(),
    }
}

impl Render for AiView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let m = self.metrics;
        let t = self.theme;
        let any_running = self.status.chat_running || self.status.fim_running;

        let ram_disk = self.texts.t_fill(
            "escritorio.ai_panel_ram_disco",
            &[
                ("ram", &gib(self.status.mem_avail)),
                ("disco", &gib(self.status.disk_free)),
            ],
        );

        let status_bottom = if let Some((model, cur, total)) = &self.status.downloading {
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .gap(px(m.card_gap))
                .child(
                    div()
                        .text_size(px(m.font_size_small))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.ram_text)
                        .truncate()
                        .child(self.texts.t_fill(
                            "escritorio.ai_panel_descargando_estado",
                            &[
                                ("modelo", model),
                                ("actual", &gib(*cur)),
                                ("total", &gib(*total)),
                            ],
                        )),
                )
                .child(
                    div()
                        .id("ai-cancel-dl")
                        .px(px(m.card_pad + 4.0))
                        .py(px(2.0))
                        .rounded(px(m.radius_badge))
                        .bg(t.danger_bg)
                        .border_1()
                        .border_color(t.danger_border)
                        .text_size(px(m.font_size_small))
                        .text_color(t.danger_text)
                        .whitespace_nowrap()
                        .hover(move |s| s.bg(t.danger_hover_bg))
                        .on_click(cx.listener(|view, _ev, _win, cx| {
                            ai::cancel_active_download(&view.texts);
                            view.status = ai::runtime_status();
                            cx.notify();
                        }))
                        .child(self.texts.t("escritorio.ai_panel_cancelar_dl")),
                )
        } else {
            let make_pill = |label: String, running: bool| {
                let state_text = if running {
                    self.texts.t("escritorio.ai_panel_activo")
                } else {
                    self.texts.t("escritorio.ai_panel_apagado")
                };
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(m.card_pad))
                    .px(px(m.card_pad + 4.0))
                    .py(px(2.0))
                    .rounded(px(m.radius_badge))
                    .bg(if running {
                        t.slot_active_bg
                    } else {
                        t.search_bg
                    })
                    .border_1()
                    .border_color(if running {
                        t.cpu_text
                    } else {
                        t.slot_idle_border
                    })
                    .text_size(px(m.font_size_small))
                    .child(div().text_color(t.text).child(label))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if running { t.cpu_text } else { t.subtext })
                            .child(state_text),
                    )
            };

            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .gap(px(m.card_gap))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(m.card_gap))
                        .child(make_pill(
                            self.texts.t_fill(
                                "escritorio.ai_panel_chat_slot",
                                &[("puerto", &self.status.chat_port.to_string())],
                            ),
                            self.status.chat_running,
                        ))
                        .child(make_pill(
                            self.texts.t_fill(
                                "escritorio.ai_panel_fim_slot",
                                &[("puerto", &self.status.fim_port.to_string())],
                            ),
                            self.status.fim_running,
                        )),
                )
                .child(
                    div()
                        .text_size(px(m.font_size_small))
                        .text_color(t.subtext)
                        .whitespace_nowrap()
                        .child(ram_disk),
                )
        };

        let status_card = div()
            .flex()
            .flex_col()
            .justify_between()
            .w_full()
            .h(px(m.status_height))
            .p(px(m.card_pad + 4.0))
            .rounded(px(m.radius_control))
            .bg(t.slot_idle_bg)
            .border_1()
            .border_color(t.slot_idle_border)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .child(
                        div()
                            .text_size(px(m.font_size_title))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text)
                            .child(self.texts.t("escritorio.ai_titulo")),
                    )
                    .child(
                        div()
                            .text_size(px(m.font_size_small))
                            .text_color(t.subtext)
                            .truncate()
                            .child(self.texts.t("escritorio.ai_panel_subtitulo")),
                    ),
            )
            .child(status_bottom);

        let chat_name = if self.chat_ref == "-" {
            self.texts.t("escritorio.ai_sin_chat")
        } else {
            friendly_name(&self.chat_ref)
        };
        let fim_name = if self.fim_ref == "-" {
            self.texts.t("escritorio.ai_sin_fim")
        } else {
            friendly_name(&self.fim_ref)
        };

        let make_ctx_btn = |ctx_val: u32, label: &'static str| {
            let active = self.ctx_size == ctx_val;
            div()
                .id(("ai-ctx", ctx_val))
                .px(px(m.card_pad + 2.0))
                .py(px(2.0))
                .rounded(px(m.radius_badge))
                .border_1()
                .bg(if active {
                    t.slot_active_bg
                } else {
                    t.search_bg
                })
                .border_color(if active {
                    t.slot_active_border
                } else {
                    t.slot_idle_border
                })
                .text_size(px(m.font_size_small * 0.92))
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if active { t.text } else { t.subtext })
                .hover(move |s| s.bg(t.slot_hover_bg))
                .on_click(cx.listener(move |view, _ev, _win, cx| {
                    view.ctx_size = ctx_val;
                    ai::save_selection(&view.chat_ref, &view.fim_ref, view.ctx_size);
                    cx.notify();
                }))
                .child(label)
        };

        let slots_card = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(m.slots_height))
            .p(px(m.card_pad + 4.0))
            .gap(px(m.card_gap))
            .rounded(px(m.radius_control))
            .bg(t.slot_idle_bg)
            .border_1()
            .border_color(t.slot_idle_border)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.0))
                    .child(
                        div()
                            .id("ai-clear-chat")
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(m.card_pad))
                            .text_size(px(m.font_size_small))
                            .on_click(cx.listener(|view, _ev, _win, cx| {
                                view.chat_ref = "-".to_owned();
                                ai::save_selection(&view.chat_ref, &view.fim_ref, view.ctx_size);
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.visual_badge_text)
                                    .child(self.texts.t("escritorio.ai_panel_etiqueta_chat")),
                            )
                            .child(div().text_color(t.text).truncate().child(chat_name)),
                    )
                    .child(
                        div()
                            .id("ai-clear-fim")
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(m.card_pad))
                            .text_size(px(m.font_size_small))
                            .on_click(cx.listener(|view, _ev, _win, cx| {
                                view.fim_ref = "-".to_owned();
                                ai::save_selection(&view.chat_ref, &view.fim_ref, view.ctx_size);
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.bg_badge_text)
                                    .child(self.texts.t("escritorio.ai_panel_etiqueta_fim")),
                            )
                            .child(div().text_color(t.text).truncate().child(fim_name)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(m.card_pad * 0.75))
                    .child(make_ctx_btn(4096, "4K"))
                    .child(make_ctx_btn(8192, "8K"))
                    .child(make_ctx_btn(16384, "16K"))
                    .child(make_ctx_btn(32768, "32K")),
            )
            .child(
                div()
                    .id("ai-power-btn")
                    .px(px(m.inner_pad + 2.0))
                    .py(px(m.card_pad + 2.0))
                    .rounded(px(m.radius_badge))
                    .border_1()
                    .bg(if any_running {
                        t.danger_bg
                    } else {
                        t.slot_active_bg
                    })
                    .border_color(if any_running {
                        t.danger_border
                    } else {
                        t.cpu_text
                    })
                    .text_size(px(m.font_size_small))
                    .font_weight(FontWeight::BOLD)
                    .text_color(if any_running {
                        t.danger_text
                    } else {
                        t.cpu_text
                    })
                    .whitespace_nowrap()
                    .hover(move |s| {
                        s.bg(if any_running {
                            t.danger_hover_bg
                        } else {
                            t.slot_hover_bg
                        })
                    })
                    .on_click(cx.listener(|view, _ev, _win, cx| {
                        view.toggle_servers(cx);
                    }))
                    .child(if any_running {
                        self.texts.t("escritorio.ai_panel_detener")
                    } else {
                        self.texts.t("escritorio.ai_panel_iniciar")
                    }),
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
                        .child(self.texts.t("escritorio.ai_panel_buscar")),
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

        let mut cat_row = div()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .gap(px(m.card_pad * 0.8));

        for (i, cat) in category_list().into_iter().enumerate() {
            let active = self.category == cat;
            let label = short_category_label(&cat, &self.texts);
            cat_row = cat_row.child(
                div()
                    .id(("ai-cat", i))
                    .flex_1()
                    .py(px(3.0))
                    .px(px(4.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(m.radius_badge))
                    .border_1()
                    .bg(if active {
                        t.slot_active_bg
                    } else {
                        t.search_bg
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
                    .whitespace_nowrap()
                    .hover(move |s| s.bg(t.slot_hover_bg))
                    .on_click(cx.listener(move |view, _ev, _win, cx| {
                        view.set_category(cat.clone(), cx);
                    }))
                    .child(label),
            );
        }

        let filter_box = div()
            .flex()
            .flex_col()
            .justify_between()
            .w_full()
            .h(px(m.filter_height))
            .gap(px(m.card_gap))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .h(px((m.filter_height - m.card_gap) * 0.56))
                    .px(px(m.inner_pad))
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
            .child(cat_row);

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
                    .child(self.texts.t("escritorio.ai_panel_vacio")),
            );
        } else {
            for pos in range {
                let Some(&idx) = self.filtered.get(pos) else {
                    continue;
                };
                let Some(item) = self.catalog.get(idx) else {
                    continue;
                };
                let is_selected = pos == selected;
                let is_assigned = item.reference == self.chat_ref || item.reference == self.fim_ref;

                let state_badge = if item.downloaded {
                    div()
                        .px(px(m.card_pad))
                        .rounded(px(m.radius_badge))
                        .bg(t.slot_active_bg)
                        .text_size(px(m.font_size_small * 0.88))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.cpu_text)
                        .whitespace_nowrap()
                        .child(self.texts.t("escritorio.ai_panel_instalado"))
                } else if item.partial_bytes > 0 {
                    div()
                        .px(px(m.card_pad))
                        .rounded(px(m.radius_badge))
                        .bg(t.search_bg)
                        .text_size(px(m.font_size_small * 0.88))
                        .text_color(t.ram_text)
                        .whitespace_nowrap()
                        .child(self.texts.t_fill(
                            "escritorio.ai_panel_parcial",
                            &[("actual", &gib(item.partial_bytes))],
                        ))
                } else {
                    div()
                        .px(px(m.card_pad))
                        .rounded(px(m.radius_badge))
                        .bg(t.visual_badge_bg)
                        .text_size(px(m.font_size_small * 0.88))
                        .text_color(t.visual_badge_text)
                        .whitespace_nowrap()
                        .child(format!("{} GB", gib(item.size_bytes)))
                };

                let mut meta_line = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .min_w_0()
                    .gap(px(m.card_gap))
                    .child(
                        div()
                            .text_size(px(m.font_size_small))
                            .text_color(t.subtext)
                            .truncate()
                            .child(item.note.clone()),
                    );

                if let Some(capable) = item.agent_capable {
                    meta_line = meta_line.child(
                        div()
                            .px(px(m.card_pad))
                            .rounded(px(m.radius_badge))
                            .bg(if capable {
                                t.visual_badge_bg
                            } else {
                                t.search_bg
                            })
                            .text_size(px(m.font_size_small * 0.85))
                            .text_color(if capable {
                                t.visual_badge_text
                            } else {
                                t.subtext
                            })
                            .whitespace_nowrap()
                            .child(if capable {
                                self.texts.t("escritorio.ai_panel_agente_si")
                            } else {
                                self.texts.t("escritorio.ai_panel_agente_no")
                            }),
                    );
                }

                if item.heavy_for_ram {
                    meta_line = meta_line.child(
                        div()
                            .px(px(m.card_pad))
                            .rounded(px(m.radius_badge))
                            .bg(t.danger_bg)
                            .text_size(px(m.font_size_small * 0.85))
                            .text_color(t.danger_text)
                            .whitespace_nowrap()
                            .child(self.texts.t("escritorio.ai_panel_ram_pesado")),
                    );
                }

                let action_label = if !item.downloaded {
                    self.texts.t("escritorio.ai_panel_instalar")
                } else if is_assigned {
                    self.texts.t("escritorio.ai_panel_seleccionado")
                } else if item.is_fim {
                    self.texts.t("escritorio.ai_panel_usar_fim")
                } else {
                    self.texts.t("escritorio.ai_panel_usar_chat")
                };

                let action_btn = div()
                    .id(("ai-act", idx))
                    .px(px(m.inner_pad * 0.9))
                    .py(px(m.card_pad))
                    .rounded(px(m.radius_badge))
                    .border_1()
                    .bg(if is_assigned {
                        t.slot_active_bg
                    } else if item.downloaded {
                        t.search_bg
                    } else {
                        t.visual_badge_bg
                    })
                    .border_color(if is_assigned {
                        t.cpu_text
                    } else if item.downloaded {
                        t.slot_active_border
                    } else {
                        t.visual_badge_text
                    })
                    .text_size(px(m.font_size_small))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if is_assigned {
                        t.cpu_text
                    } else if item.downloaded {
                        t.text
                    } else {
                        t.visual_badge_text
                    })
                    .whitespace_nowrap()
                    .hover(move |s| s.bg(t.slot_hover_bg))
                    .on_click(cx.listener(move |view, _ev, _win, cx| {
                        view.activate_item(idx, cx);
                    }))
                    .child(action_label);

                let card = div()
                    .id(("ai-card", idx))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .h(px(m.card_height))
                    .px(px(m.card_pad + 4.0))
                    .gap(px(m.card_gap))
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
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .min_w_0()
                                    .gap(px(m.card_gap))
                                    .child(state_badge)
                                    .child(
                                        div()
                                            .text_size(px(m.font_size_normal))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(t.text)
                                            .truncate()
                                            .child(item.name.clone()),
                                    ),
                            )
                            .child(meta_line),
                    )
                    .child(action_btn);

                list = list.child(card);
            }
        }

        let footer = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .w_full()
            .h(px(m.footer_height))
            .text_size(px(m.font_size_small * 0.92))
            .text_color(t.subtext)
            .truncate()
            .child(self.texts.t("escritorio.ai_panel_ayuda"));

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
            .child(status_card)
            .child(slots_card)
            .child(filter_box)
            .child(list)
            .child(footer);

        // Marco exterior concéntrico pegado a la izquierda.
        div()
            .id("md-ai-root")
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
