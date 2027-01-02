//! Lógica pura del lanzador de aplicaciones (`Super + A`).
//!
//! Separa la construcción, ranking difuso, ventana deslizante de iconos y
//! geometría adaptativa concéntrica de la capa gráfica (GPUI) y del IPC.

use std::ops::Range;
use std::path::PathBuf;

use crate::desktop::{DesktopEntry, IconIndex};
use crate::fuzzy::score;

/// Una aplicación preparada para el lanzador minimalista.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherItem {
    pub name: String,
    pub generic_name: String,
    pub exec: String,
    pub terminal: bool,
    pub icon: Option<PathBuf>,
}

/// Construye la lista ordenada de aplicaciones con sus rutas de icono resueltas.
pub fn build_launcher_items(entries: &[DesktopEntry], icons: &IconIndex) -> Vec<LauncherItem> {
    let mut items: Vec<LauncherItem> = entries
        .iter()
        .map(|entry| LauncherItem {
            name: entry.name.clone(),
            generic_name: entry.generic_name.clone(),
            exec: entry.exec.clone(),
            terminal: entry.terminal,
            icon: icons.resolve(&entry.icon),
        })
        .collect();

    items.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.exec.cmp(&b.exec))
    });
    items
}

/// Filtra y ordena `items` según `query`, devolviendo índices en el orden a mostrar.
pub fn rank_launcher_items(items: &[LauncherItem], query: &str) -> Vec<usize> {
    let query = query.trim();
    if query.is_empty() {
        let mut indices: Vec<usize> = (0..items.len()).collect();
        indices.sort_by(|&a, &b| {
            items[a]
                .name
                .to_lowercase()
                .cmp(&items[b].name.to_lowercase())
                .then(a.cmp(&b))
        });
        return indices;
    }

    let query = query.to_lowercase();
    let mut hits: Vec<(u8, usize)> = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let relevance = match score(&query, &item.name) {
            Some(value) => Some(value),
            None => {
                if item.generic_name.is_empty() {
                    None
                } else {
                    score(&query, &item.generic_name).map(|value| value.saturating_add(4))
                }
            }
        };
        if let Some(value) = relevance {
            hits.push((value, index));
        }
    }

    hits.sort_unstable();
    hits.into_iter().map(|(_, index)| index).collect()
}

/// Calcula el subrango deslizante de iconos visibles centrado alrededor de `selected`.
pub fn visible_icon_range(total: usize, selected: usize, max_visible: usize) -> Range<usize> {
    if total == 0 || max_visible == 0 {
        return 0..0;
    }
    let sel = selected.min(total - 1);
    let count = total.min(max_visible);
    let half = count / 2;
    let start = sel.saturating_sub(half).min(total - count);
    start..(start + count)
}

/// Geometría adaptativa con bordes concéntricos exactos:
/// `R_int = max(0, R_ext - P - B)` en cada nivel anidado.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LauncherMetrics {
    pub outer_border: f32,
    pub inner_border: f32,
    pub control_border: f32,
    pub frame_gap: f32,
    pub inner_pad: f32,
    pub slot_pad: f32,
    pub slot_gap: f32,
    pub section_gap: f32,
    pub top_margin: f32,
    pub radius_outer: f32,
    pub radius_inner: f32,
    pub radius_control: f32,
    pub radius_icon: f32,
    pub icon_size: f32,
    pub slot_size: f32,
    pub search_height: f32,
    pub font_size_search: f32,
    pub font_size_caption: f32,
    pub caption_height: f32,
    pub visible_slots: usize,
    pub window_width: f32,
    pub window_height: f32,
}

impl LauncherMetrics {
    /// Deriva todas las medidas y radios desde las dimensiones lógicas de la pantalla.
    pub fn from_screen(screen_w: f32, screen_h: f32) -> Self {
        let w = screen_w.max(360.0);
        let h = screen_h.max(360.0);

        let outer_border = 1.0_f32;
        let inner_border = 1.0_f32;
        let control_border = 1.0_f32;

        let frame_gap = (h * 0.0046).round().clamp(4.0, 10.0);
        let inner_pad = (h * 0.0083).round().clamp(6.0, 18.0);
        let slot_pad = (h * 0.0046).round().clamp(4.0, 12.0);
        let slot_gap = (h * 0.0055).round().clamp(4.0, 12.0);
        let section_gap = (h * 0.0065).round().clamp(5.0, 14.0);
        let top_margin = (h * 0.032).round().clamp(14.0, 72.0);

        let radius_outer = (h * 0.0222).round().clamp(18.0, 42.0);
        let radius_inner = (radius_outer - frame_gap - outer_border).max(0.0);
        let radius_control = (radius_inner - inner_pad - inner_border).max(0.0);
        let radius_icon = (radius_control - slot_pad - control_border).max(0.0);

        let icon_size = (h * 0.0315).round().clamp(22.0, 64.0);
        let slot_size = icon_size + 2.0 * (slot_pad + control_border);
        let search_height = (h * 0.0333).round().clamp(28.0, 56.0);
        let font_size_search = (h * 0.013).round().clamp(11.0, 22.0);
        let font_size_caption = (h * 0.0111).round().clamp(10.0, 18.0);
        let caption_height = (font_size_caption * 1.45).round();

        let chrome_x = 2.0 * (frame_gap + outer_border + inner_pad + inner_border);
        let max_content_w = (w * 0.88 - chrome_x).max(slot_size);
        let visible_slots =
            (((max_content_w + slot_gap) / (slot_size + slot_gap)).floor() as usize).clamp(1, 7);
        let row_w = (visible_slots as f32) * slot_size
            + (visible_slots.saturating_sub(1) as f32) * slot_gap;
        let window_width = (row_w + chrome_x).round();

        let chrome_y = 2.0 * (frame_gap + outer_border + inner_pad + inner_border);
        let window_height =
            (chrome_y + search_height + section_gap + slot_size + section_gap + caption_height)
                .round();

        Self {
            outer_border,
            inner_border,
            control_border,
            frame_gap,
            inner_pad,
            slot_pad,
            slot_gap,
            section_gap,
            top_margin,
            radius_outer,
            radius_inner,
            radius_control,
            radius_icon,
            icon_size,
            slot_size,
            search_height,
            font_size_search,
            font_size_caption,
            caption_height,
            visible_slots,
            window_width,
            window_height,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, generic_name: &str) -> LauncherItem {
        LauncherItem {
            name: name.to_owned(),
            generic_name: generic_name.to_owned(),
            exec: name.to_lowercase(),
            terminal: false,
            icon: None,
        }
    }

    #[test]
    fn concentric_radii_and_responsive_bounds() {
        let resolutions = [
            (800.0, 600.0),
            (1366.0, 768.0),
            (1920.0, 1080.0),
            (2560.0, 1440.0),
            (3840.0, 2160.0),
        ];

        for (w, h) in resolutions {
            let m = LauncherMetrics::from_screen(w, h);
            let expected_inner = (m.radius_outer - m.frame_gap - m.outer_border).max(0.0);
            let expected_control = (m.radius_inner - m.inner_pad - m.inner_border).max(0.0);
            let expected_icon = (m.radius_control - m.slot_pad - m.control_border).max(0.0);

            assert!((m.radius_inner - expected_inner).abs() < f32::EPSILON);
            assert!((m.radius_control - expected_control).abs() < f32::EPSILON);
            assert!((m.radius_icon - expected_icon).abs() < f32::EPSILON);
            assert!(
                m.window_width <= w * 0.90,
                "width {} exceeds 90% of {w}",
                m.window_width
            );
        }

        let hd = LauncherMetrics::from_screen(1920.0, 1080.0);
        assert!(hd.slot_size >= 44.0);
    }

    #[test]
    fn ranks_alphabetically_without_query_and_by_relevance_with_query() {
        let items = vec![
            item("mi terminal", ""),
            item("Terminal", ""),
            item("intercambio", ""),
            item("Brave", "Navegador web"),
        ];

        assert_eq!(rank_launcher_items(&items, ""), vec![3, 2, 0, 1]);
        assert_eq!(rank_launcher_items(&items, "ter"), vec![1, 0, 2]);
        assert_eq!(rank_launcher_items(&items, "navegador"), vec![3]);
    }

    #[test]
    fn visible_icon_range_tracks_selection() {
        assert_eq!(visible_icon_range(0, 0, 7), 0..0);
        assert_eq!(visible_icon_range(4, 2, 7), 0..4);
        assert_eq!(visible_icon_range(20, 0, 7), 0..7);
        assert_eq!(visible_icon_range(20, 10, 7), 7..14);
        assert_eq!(visible_icon_range(20, 19, 7), 13..20);
        assert_eq!(visible_icon_range(10, 99, 5), 5..10);
    }

    #[test]
    fn build_launcher_items_sorts_and_resolves_icons() {
        let entries = vec![
            DesktopEntry {
                name: "Zeta".to_owned(),
                icon: String::new(),
                generic_name: String::new(),
                exec: "zeta".to_owned(),
                terminal: false,
            },
            DesktopEntry {
                name: "Alfa".to_owned(),
                icon: String::new(),
                generic_name: "Tool".to_owned(),
                exec: "alfa".to_owned(),
                terminal: true,
            },
        ];
        let icons = IconIndex::default();
        let items = build_launcher_items(&entries, &icons);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "Alfa");
        assert!(items[0].terminal);
        assert_eq!(items[1].name, "Zeta");
    }
}
