//! Filtro puro y geometría adaptativa concéntrica para el selector de emojis.

/// Entrada normalizada del catálogo de emojis lista para filtrar y renderizar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmojiItem {
    pub emoji: String,
    pub name: String,
    pub category: &'static str,
}

/// Filtra y ordena índices de emojis por categoría y búsqueda difusa/subcadena.
pub fn filter_emojis(items: &[EmojiItem], category: &str, query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    let has_query = !q.is_empty();
    let mut hits: Vec<(u8, usize)> = Vec::new();

    for (idx, item) in items.iter().enumerate() {
        if category != "all" && item.category != category {
            continue;
        }
        let relevance = if !has_query {
            0
        } else {
            let best = crate::fuzzy::score(&q, &item.name)
                .or_else(|| item.emoji.contains(&q).then_some(0))
                .or_else(|| item.name.to_lowercase().contains(&q).then_some(3));
            match best {
                Some(score) => score,
                None => continue,
            }
        };
        hits.push((relevance, idx));
    }

    hits.sort_unstable();
    hits.into_iter().map(|(_, idx)| idx).collect()
}

/// Geometría adaptativa concéntrica para la cuadrícula centrada de emojis:
/// `R_int = max(0, R_ext - P - B)` en cada nivel anidado.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EmojiMetrics {
    pub outer_border: f32,
    pub inner_border: f32,
    pub control_border: f32,
    pub frame_gap: f32,
    pub inner_pad: f32,
    pub card_pad: f32,
    pub section_gap: f32,
    pub cell_gap: f32,
    pub radius_outer: f32,
    pub radius_inner: f32,
    pub radius_control: f32,
    pub radius_badge: f32,
    pub window_width: f32,
    pub window_height: f32,
    pub header_height: f32,
    pub search_height: f32,
    pub tabs_height: f32,
    pub preview_height: f32,
    pub footer_height: f32,
    pub cell_size: f32,
    pub grid_width: f32,
    pub grid_height: f32,
    pub columns: usize,
    pub visible_rows: usize,
    pub font_size_title: f32,
    pub font_size_emoji: f32,
    pub font_size_normal: f32,
    pub font_size_small: f32,
}

impl EmojiMetrics {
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
        let section_gap = (h * 0.0085).round().clamp(7.0, 15.0);
        let cell_gap = (h * 0.0055).round().clamp(4.0, 10.0);

        let radius_outer = (h * 0.025).round().clamp(22.0, 44.0);
        let radius_inner = (radius_outer - frame_gap - outer_border).max(0.0);
        let radius_control = (radius_inner - inner_pad - inner_border).max(0.0);
        let radius_badge = (radius_control - card_pad - control_border).max(0.0);

        let cell_size = (h * 0.064).round().clamp(54.0, 96.0);
        let chrome_x = 2.0 * (frame_gap + outer_border + inner_pad + inner_border);
        let scrollbar_reserve = 4.0 + cell_gap;
        let target_w = (w * 0.38)
            .round()
            .clamp(440.0, 820.0)
            .min((w * 0.90).floor());
        let avail_grid_w = (target_w - chrome_x - scrollbar_reserve).max(cell_size * 5.0);
        let columns =
            (((avail_grid_w + cell_gap) / (cell_size + cell_gap)).floor() as usize).clamp(5, 9);
        let grid_width =
            (columns as f32) * cell_size + (columns.saturating_sub(1) as f32) * cell_gap;
        let window_width = (chrome_x + grid_width + scrollbar_reserve)
            .round()
            .min((w * 0.92).floor());

        let header_height = (h * 0.032).round().clamp(26.0, 44.0);
        let search_height = (h * 0.036).round().clamp(30.0, 50.0);
        let tab_row_h = (h * 0.028).round().clamp(24.0, 38.0);
        let tab_rows = if window_width < 660.0 { 2.0 } else { 1.0 };
        let tabs_height = (tab_rows * tab_row_h + (tab_rows - 1.0) * cell_gap).round();
        let preview_height = (h * 0.036).round().clamp(30.0, 48.0);
        let footer_height = (h * 0.022).round().clamp(18.0, 32.0);

        let chrome_y = 2.0 * (frame_gap + outer_border + inner_pad + inner_border);
        let target_h = (h * 0.62)
            .round()
            .clamp(440.0, 760.0)
            .min((h * 0.88).floor());
        let fixed_y = chrome_y
            + header_height
            + search_height
            + tabs_height
            + preview_height
            + footer_height
            + section_gap * 5.0;
        let avail_grid_h = (target_h - fixed_y).max(cell_size * 4.0);
        let visible_rows =
            (((avail_grid_h + cell_gap) / (cell_size + cell_gap)).floor() as usize).clamp(4, 7);
        let grid_height =
            (visible_rows as f32) * cell_size + (visible_rows.saturating_sub(1) as f32) * cell_gap;
        let window_height = (fixed_y + grid_height).round().min((h * 0.90).floor());

        let font_size_title = (h * 0.015).round().clamp(13.0, 22.0);
        let font_size_emoji = (cell_size * 0.44).round().clamp(22.0, 42.0);
        let font_size_normal = (h * 0.0122).round().clamp(11.0, 19.0);
        let font_size_small = (h * 0.010).round().clamp(9.0, 15.0);

        Self {
            outer_border,
            inner_border,
            control_border,
            frame_gap,
            inner_pad,
            card_pad,
            section_gap,
            cell_gap,
            radius_outer,
            radius_inner,
            radius_control,
            radius_badge,
            window_width,
            window_height,
            header_height,
            search_height,
            tabs_height,
            preview_height,
            footer_height,
            cell_size,
            grid_width,
            grid_height,
            columns,
            visible_rows,
            font_size_title,
            font_size_emoji,
            font_size_normal,
            font_size_small,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emoji_metrics_concentric_and_fit_screens() {
        let cases = [
            (1024.0_f32, 768.0_f32),
            (1366.0, 768.0),
            (1920.0, 1080.0),
            (2560.0, 1440.0),
            (3840.0, 2160.0),
        ];

        for (w, h) in cases {
            let m = EmojiMetrics::from_screen(w, h);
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
            assert!((5..=9).contains(&m.columns));
            assert!((4..=7).contains(&m.visible_rows));
        }
    }

    #[test]
    fn filter_emojis_respects_category_and_query() {
        let items = vec![
            EmojiItem {
                emoji: "😀".to_owned(),
                name: "cara sonriente".to_owned(),
                category: "smileys",
            },
            EmojiItem {
                emoji: "🍕".to_owned(),
                name: "pizza".to_owned(),
                category: "food",
            },
            EmojiItem {
                emoji: "🚀".to_owned(),
                name: "cohete".to_owned(),
                category: "travel",
            },
            EmojiItem {
                emoji: "🍔".to_owned(),
                name: "hamburguesa".to_owned(),
                category: "food",
            },
        ];

        assert_eq!(filter_emojis(&items, "all", ""), vec![0, 1, 2, 3]);
        assert_eq!(filter_emojis(&items, "food", ""), vec![1, 3]);
        assert_eq!(filter_emojis(&items, "all", "piz"), vec![1]);
        assert_eq!(filter_emojis(&items, "all", "🚀"), vec![2]);
        assert!(filter_emojis(&items, "smileys", "pizza").is_empty());
    }
}
