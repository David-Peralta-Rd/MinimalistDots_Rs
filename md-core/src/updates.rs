//! Novedades mostradas en la bienvenida (`updates.toml`).

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Update {
    pub titulo: String,
    #[serde(default)]
    pub descripcion: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct UpdatesFile {
    #[serde(default)]
    novedad: Vec<Update>,
}

/// Lee las novedades de `path`. Si el archivo no existe o es inválido, devuelve
/// una lista vacía.
pub fn load_updates(path: &std::path::Path) -> Vec<Update> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    toml::from_str::<UpdatesFile>(&text)
        .map(|file| file.novedad)
        .unwrap_or_default()
}

/// Geometría adaptativa concéntrica para la pantalla de bienvenida centrada:
/// `R_int = max(0, R_ext - P - B)` en cada nivel anidado.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WelcomeMetrics {
    pub outer_border: f32,
    pub inner_border: f32,
    pub control_border: f32,
    pub frame_gap: f32,
    pub inner_pad: f32,
    pub card_pad: f32,
    pub section_gap: f32,
    pub row_gap: f32,
    pub radius_outer: f32,
    pub radius_inner: f32,
    pub radius_control: f32,
    pub radius_badge: f32,
    pub window_width: f32,
    pub window_height: f32,
    pub sidebar_width: f32,
    pub hero_height: f32,
    pub section_header_height: f32,
    pub action_card_height: f32,
    pub update_card_height: f32,
    pub footer_height: f32,
    pub list_height: f32,
    pub body_height: f32,
    pub font_size_title: f32,
    pub font_size_section: f32,
    pub font_size_normal: f32,
    pub font_size_small: f32,
    pub visible_cards: usize,
}

impl WelcomeMetrics {
    /// Deriva medidas y radios concéntricos exactos según la resolución lógica.
    pub fn from_screen(screen_w: f32, screen_h: f32) -> Self {
        let w = screen_w.max(640.0);
        let h = screen_h.max(480.0);

        let outer_border = 1.0_f32;
        let inner_border = 1.0_f32;
        let control_border = 1.0_f32;

        let frame_gap = (h * 0.0055).round().clamp(4.0, 10.0);
        let inner_pad = (h * 0.0092).round().clamp(8.0, 16.0);
        let card_pad = (h * 0.0046).round().clamp(4.0, 9.0);
        let section_gap = (h * 0.010).round().clamp(8.0, 18.0);
        let row_gap = (h * 0.0065).round().clamp(5.0, 12.0);

        let radius_outer = (h * 0.027).round().clamp(24.0, 48.0);
        let radius_inner = (radius_outer - frame_gap - outer_border).max(0.0);
        let radius_control = (radius_inner - inner_pad - inner_border).max(0.0);
        let radius_badge = (radius_control - card_pad - control_border).max(0.0);

        let window_width = (w * 0.56)
            .round()
            .clamp(620.0, 1260.0)
            .min((w * 0.90).floor());
        let chrome_x = 2.0 * (frame_gap + outer_border + inner_pad + inner_border);
        let inner_w = (window_width - chrome_x).max(480.0);
        let sidebar_width = (inner_w * 0.34).round().clamp(210.0, 360.0);

        let hero_height = (h * 0.072).round().clamp(58.0, 112.0);
        let section_header_height = (h * 0.028).round().clamp(24.0, 42.0);
        let action_card_height = (h * 0.056).round().clamp(48.0, 84.0);
        let update_card_height = (h * 0.096).round().clamp(84.0, 148.0);
        let footer_height = (h * 0.036).round().clamp(30.0, 52.0);

        let font_size_title = (h * 0.022).round().clamp(18.0, 32.0);
        let font_size_section = (h * 0.0135).round().clamp(12.0, 21.0);
        let font_size_normal = (h * 0.0122).round().clamp(11.0, 19.0);
        let font_size_small = (h * 0.0105).round().clamp(9.5, 16.0);

        let chrome_y = 2.0 * (frame_gap + outer_border + inner_pad + inner_border);
        let target_h = (h * 0.64)
            .round()
            .clamp(460.0, 860.0)
            .min((h * 0.88).floor());
        let fixed_y = chrome_y + hero_height + footer_height + section_gap * 2.0;
        let sidebar_content_h =
            section_header_height + row_gap + 5.0 * action_card_height + 4.0 * row_gap;
        let avail_list_h = (target_h - fixed_y - section_header_height - row_gap)
            .max(sidebar_content_h - section_header_height - row_gap);
        let visible_cards = (((avail_list_h + row_gap) / (update_card_height + row_gap)).floor()
            as usize)
            .clamp(3, 6);

        let list_height = (visible_cards as f32) * update_card_height
            + (visible_cards.saturating_sub(1) as f32) * row_gap;
        let body_height = (section_header_height + row_gap + list_height).max(sidebar_content_h);
        let window_height = (fixed_y + body_height).round().min((h * 0.90).floor());

        Self {
            outer_border,
            inner_border,
            control_border,
            frame_gap,
            inner_pad,
            card_pad,
            section_gap,
            row_gap,
            radius_outer,
            radius_inner,
            radius_control,
            radius_badge,
            window_width,
            window_height,
            sidebar_width,
            hero_height,
            section_header_height,
            action_card_height,
            update_card_height,
            footer_height,
            list_height,
            body_height,
            font_size_title,
            font_size_section,
            font_size_normal,
            font_size_small,
            visible_cards,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn parses_updates() {
        let path = std::env::temp_dir().join("md_updates_test.toml");
        let Ok(mut file) = std::fs::File::create(&path) else {
            return;
        };
        let _ = writeln!(file, "[[novedad]]");
        let _ = writeln!(file, "titulo = \"Hola\"");
        let _ = writeln!(file, "descripcion = \"mundo\"");
        let updates = load_updates(&path);
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].titulo, "Hola");
        assert_eq!(updates[0].descripcion, "mundo");
    }

    #[test]
    fn missing_file_returns_empty() {
        let path = std::env::temp_dir().join("md_updates_missing.toml");
        let _ = std::fs::remove_file(&path);
        assert!(load_updates(&path).is_empty());
    }

    #[test]
    fn welcome_metrics_concentric_and_fits_resolutions() {
        let cases = [
            (1024.0_f32, 768.0_f32),
            (1366.0, 768.0),
            (1920.0, 1080.0),
            (2560.0, 1440.0),
            (3840.0, 2160.0),
        ];

        for (w, h) in cases {
            let m = WelcomeMetrics::from_screen(w, h);
            assert!(
                m.window_width <= w * 0.92,
                "width overflow at {w}x{h}: {}",
                m.window_width
            );
            assert!(
                m.window_height <= h * 0.92,
                "height overflow at {w}x{h}: {}",
                m.window_height
            );
            assert!(
                (m.radius_inner - (m.radius_outer - m.frame_gap - m.outer_border).max(0.0)).abs()
                    < 1e-4,
                "inner radius mismatch at {w}x{h}"
            );
            assert!(
                (m.radius_control - (m.radius_inner - m.inner_pad - m.inner_border).max(0.0)).abs()
                    < 1e-4,
                "control radius mismatch at {w}x{h}"
            );
            assert!(
                (m.radius_badge - (m.radius_control - m.card_pad - m.control_border).max(0.0))
                    .abs()
                    < 1e-4,
                "badge radius mismatch at {w}x{h}"
            );
            assert!((3..=6).contains(&m.visible_cards));
            assert!(m.sidebar_width < m.window_width * 0.45);
        }
    }
}
