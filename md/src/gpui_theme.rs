//! Puente entre `theme/palette.toml` (`md_core::Palette`) y colores `gpui::Rgba`.
//!
//! Base compartida para todas las interfaces nativas en GPUI: ningún componente
//! define colores hexadecimales a mano.

use gpui::Rgba;
use md_core::{Color, Palette};

/// Convierte un color RGB de `md_core` y un alfa `0..=255` en `gpui::Rgba`.
pub fn to_rgba(color: Color, alpha: u8) -> Rgba {
    gpui::rgba(u32::from_be_bytes([color.r(), color.g(), color.b(), alpha]))
}

/// Tokens semánticos de color para las superficies nativas en GPUI.
#[derive(Debug, Clone, Copy)]
pub struct GpuiTheme {
    pub outer_bg: Rgba,
    pub outer_border: Rgba,
    pub inner_bg: Rgba,
    pub inner_border: Rgba,
    pub search_bg: Rgba,
    pub search_border: Rgba,
    pub slot_idle_bg: Rgba,
    pub slot_idle_border: Rgba,
    pub slot_hover_bg: Rgba,
    pub slot_hover_border: Rgba,
    pub slot_active_bg: Rgba,
    pub slot_active_border: Rgba,
    pub text: Rgba,
    pub subtext: Rgba,
    pub cursor: Rgba,
    pub badge_bg: Rgba,
    pub badge_text: Rgba,
    pub danger_bg: Rgba,
    pub danger_hover_bg: Rgba,
    pub danger_border: Rgba,
    pub danger_text: Rgba,
    pub visual_badge_bg: Rgba,
    pub visual_badge_text: Rgba,
    pub bg_badge_bg: Rgba,
    pub bg_badge_text: Rgba,
    pub ram_text: Rgba,
    pub cpu_text: Rgba,
}

impl GpuiTheme {
    /// Deriva todos los tokens desde la paleta oficial `theme/palette.toml`.
    pub fn from_palette(p: &Palette) -> Self {
        Self {
            outer_bg: to_rgba(p.background, 0xEC),
            outer_border: to_rgba(p.border_inactive, 0xEA),
            inner_bg: to_rgba(p.card, 0xF7),
            inner_border: to_rgba(p.border_active, 0xBA),
            search_bg: to_rgba(p.surface, 0xF2),
            search_border: to_rgba(p.accent_blue, 0xD0),
            slot_idle_bg: to_rgba(p.surface, 0x88),
            slot_idle_border: to_rgba(p.border_inactive, 0x99),
            slot_hover_bg: to_rgba(p.hover, 0xF0),
            slot_hover_border: to_rgba(p.accent_blue, 0xD8),
            slot_active_bg: to_rgba(p.selection, 0xFA),
            slot_active_border: to_rgba(p.border_active, 0xF5),
            text: to_rgba(p.text, 0xFF),
            subtext: to_rgba(p.subtext, 0xFF),
            cursor: to_rgba(p.border_active, 0xFF),
            badge_bg: to_rgba(p.accent_blue, 0x38),
            badge_text: to_rgba(p.contrast_light, 0xFF),
            danger_bg: to_rgba(p.accent_red, 0x26),
            danger_hover_bg: to_rgba(p.accent_red, 0x55),
            danger_border: to_rgba(p.accent_red, 0xD8),
            danger_text: to_rgba(p.accent_red, 0xFF),
            visual_badge_bg: to_rgba(p.accent_cyan, 0x2C),
            visual_badge_text: to_rgba(p.accent_cyan, 0xFF),
            bg_badge_bg: to_rgba(p.accent_magenta, 0x2C),
            bg_badge_text: to_rgba(p.accent_magenta, 0xFF),
            ram_text: to_rgba(p.accent_yellow, 0xFF),
            cpu_text: to_rgba(p.accent_green, 0xFF),
        }
    }
}
