//! Atajos de teclado exportados por Hyprland (`keybinds.json`).

use serde::Deserialize;

use crate::menu::MenuEntry;

/// Un atajo exportado por `export_keybinds.lua`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Keybind {
    pub category: String,
    /// `mod` es palabra reservada de Rust: se lee del JSON con `rename`.
    #[serde(rename = "mod")]
    pub modifier: String,
    pub key: String,
    pub description: String,
    #[serde(default)]
    pub kind: String,
}

/// Parsea el contenido de `keybinds.json` (un array de objetos).
pub fn parse_keybinds(json: &str) -> Result<Vec<Keybind>, serde_json::Error> {
    serde_json::from_str(json)
}

/// Convierte los atajos en entradas de menú, agrupadas por categoría (orden
/// alfabético, como `jq group_by(.category)`) y precedidas de una cabecera.
pub fn to_menu_entries(keybinds: &[Keybind]) -> Vec<MenuEntry> {
    use std::collections::BTreeMap;

    let mut groups: BTreeMap<&str, Vec<&Keybind>> = BTreeMap::new();
    for keybind in keybinds {
        groups
            .entry(keybind.category.as_str())
            .or_default()
            .push(keybind);
    }

    let mut entries = Vec::new();
    for (category, keybinds) in groups {
        entries.push(MenuEntry::new(format!("󰌌  {category}")));
        for keybind in keybinds {
            let combo = format_combo(keybind);
            entries.push(MenuEntry::new(format!(
                "   {combo}  󰁔  {}",
                keybind.description
            )));
        }
    }
    entries
}

/// Formatea la combinación de teclas de un atajo (`MOD + KEY` o `KEY`).
pub fn format_combo(kb: &Keybind) -> String {
    if kb.modifier.is_empty() {
        kb.key.clone()
    } else {
        format!("{} + {}", kb.modifier, kb.key)
    }
}

/// Lista única y ordenada alfabéticamente de categorías no vacías.
pub fn keybind_categories(keybinds: &[Keybind]) -> Vec<String> {
    let mut set = std::collections::BTreeSet::new();
    for kb in keybinds {
        let cat = kb.category.trim();
        if !cat.is_empty() {
            set.insert(cat.to_owned());
        }
    }
    set.into_iter().collect()
}

/// Filtra atajos por categoría opcional y búsqueda difusa/subcadena.
pub fn filter_keybinds(keybinds: &[Keybind], category: Option<&str>, query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    let has_query = !q.is_empty();

    let mut hits: Vec<(u8, usize)> = Vec::new();
    for (idx, kb) in keybinds.iter().enumerate() {
        if let Some(cat) = category
            && kb.category != cat
        {
            continue;
        }
        let relevance = if !has_query {
            0
        } else {
            let combo = format_combo(kb);
            let best = crate::fuzzy::score(&q, &combo)
                .or_else(|| crate::fuzzy::score(&q, &kb.description).map(|s| s.saturating_add(1)))
                .or_else(|| combo.to_lowercase().contains(&q).then_some(2))
                .or_else(|| kb.description.to_lowercase().contains(&q).then_some(3))
                .or_else(|| kb.category.to_lowercase().contains(&q).then_some(4));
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

/// Geometría adaptativa concéntrica para el visor de atajos flotante sobre Ironbar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BindsMetrics {
    pub outer_border: f32,
    pub inner_border: f32,
    pub control_border: f32,
    pub frame_gap: f32,
    pub inner_pad: f32,
    pub row_pad: f32,
    pub section_gap: f32,
    pub row_gap: f32,
    pub bottom_margin: f32,
    pub radius_outer: f32,
    pub radius_inner: f32,
    pub radius_control: f32,
    pub radius_badge: f32,
    pub window_width: f32,
    pub window_height: f32,
    pub search_height: f32,
    pub tabs_height: f32,
    pub row_height: f32,
    pub footer_height: f32,
    pub font_size_normal: f32,
    pub font_size_small: f32,
    pub visible_rows: usize,
}

impl BindsMetrics {
    /// Deriva medidas y radios concéntricos exactos según las dimensiones lógicas.
    pub fn from_screen(screen_w: f32, screen_h: f32) -> Self {
        let w = screen_w.max(480.0);
        let h = screen_h.max(480.0);

        let outer_border = 1.0_f32;
        let inner_border = 1.0_f32;
        let control_border = 1.0_f32;

        let frame_gap = (h * 0.0046).round().clamp(4.0, 10.0);
        let inner_pad = (h * 0.0083).round().clamp(6.0, 18.0);
        let row_pad = (h * 0.0046).round().clamp(4.0, 12.0);
        let section_gap = (h * 0.0074).round().clamp(6.0, 14.0);
        let row_gap = (h * 0.0037).round().clamp(3.0, 8.0);

        let bottom_margin = (h * 0.0575).round().clamp(48.0, 136.0);

        let radius_outer = (h * 0.0222).round().clamp(18.0, 42.0);
        let radius_inner = (radius_outer - frame_gap - outer_border).max(0.0);
        let radius_control = (radius_inner - inner_pad - inner_border).max(0.0);
        let radius_badge = (radius_control - row_pad - control_border).max(0.0);

        let window_width = (w * 0.44)
            .round()
            .clamp(420.0, 920.0)
            .min((w * 0.92).floor());
        let search_height = (h * 0.034).round().clamp(28.0, 52.0);
        let tabs_height = (h * 0.030).round().clamp(24.0, 44.0);
        let row_height = (h * 0.040).round().clamp(36.0, 62.0);
        let footer_height = (h * 0.022).round().clamp(18.0, 36.0);
        let font_size_normal = (h * 0.0125).round().clamp(11.0, 21.0);
        let font_size_small = (h * 0.0105).round().clamp(9.5, 17.0);

        let chrome_y = 2.0 * (frame_gap + outer_border + inner_pad + inner_border);
        let max_panel_h = (h - bottom_margin - 24.0) * 0.78;
        let fixed_h = chrome_y + search_height + tabs_height + footer_height + section_gap * 3.0;
        let avail_list_h = (max_panel_h - fixed_h).max(row_height * 4.0);
        let visible_rows =
            (((avail_list_h + row_gap) / (row_height + row_gap)).floor() as usize).clamp(4, 8);

        let list_h =
            (visible_rows as f32) * row_height + (visible_rows.saturating_sub(1) as f32) * row_gap;
        let window_height = (fixed_h + list_h).round();

        Self {
            outer_border,
            inner_border,
            control_border,
            frame_gap,
            inner_pad,
            row_pad,
            section_gap,
            row_gap,
            bottom_margin,
            radius_outer,
            radius_inner,
            radius_control,
            radius_badge,
            window_width,
            window_height,
            search_height,
            tabs_height,
            row_height,
            footer_height,
            font_size_normal,
            font_size_small,
            visible_rows,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_keybinds_array() -> Result<(), &'static str> {
        let json = r#"[
            { "category": "General", "mod": "SUPER", "key": "K", "description": "Abrir menú", "kind": "exec" },
            { "category": "Multimedia", "mod": "", "key": "XF86AudioMute", "description": "Silenciar", "kind": "media" }
        ]"#;
        let keybinds = parse_keybinds(json).map_err(|_| "no se pudo parsear")?;
        assert_eq!(keybinds.len(), 2);
        assert_eq!(keybinds[0].modifier, "SUPER");
        assert_eq!(keybinds[1].modifier, "");
        assert_eq!(keybinds[1].key, "XF86AudioMute");
        Ok(())
    }

    #[test]
    fn groups_by_category_alphabetically() {
        let keybinds = vec![
            Keybind {
                category: "Workspaces".to_owned(),
                modifier: "SUPER".to_owned(),
                key: "1".to_owned(),
                description: "Escritorio 1".to_owned(),
                kind: "dispatch".to_owned(),
            },
            Keybind {
                category: "General".to_owned(),
                modifier: "SUPER".to_owned(),
                key: "K".to_owned(),
                description: "Abrir menú".to_owned(),
                kind: "exec".to_owned(),
            },
            Keybind {
                category: "Multimedia".to_owned(),
                modifier: String::new(),
                key: "XF86AudioMute".to_owned(),
                description: "Silenciar".to_owned(),
                kind: "media".to_owned(),
            },
        ];
        let entries = to_menu_entries(&keybinds);
        let labels: Vec<&str> = entries.iter().map(|entry| entry.label.as_str()).collect();
        // Categorías alfabéticas: General, Multimedia, Workspaces.
        assert_eq!(
            labels,
            vec![
                "󰌌  General",
                "   SUPER + K  󰁔  Abrir menú",
                "󰌌  Multimedia",
                "   XF86AudioMute  󰁔  Silenciar",
                "󰌌  Workspaces",
                "   SUPER + 1  󰁔  Escritorio 1",
            ]
        );
    }

    #[test]
    fn omits_modifier_when_empty() {
        let keybinds = vec![Keybind {
            category: "Multimedia".to_owned(),
            modifier: String::new(),
            key: "XF86AudioRaiseVolume".to_owned(),
            description: "Subir volumen".to_owned(),
            kind: "media".to_owned(),
        }];
        let entries = to_menu_entries(&keybinds);
        assert_eq!(
            entries[1].label,
            "   XF86AudioRaiseVolume  󰁔  Subir volumen"
        );
    }

    #[test]
    fn filters_keybinds_by_category_and_query() {
        let keybinds = vec![
            Keybind {
                category: "Sistema".to_owned(),
                modifier: "SUPER".to_owned(),
                key: "G".to_owned(),
                description: "Gestor de procesos".to_owned(),
                kind: "exec".to_owned(),
            },
            Keybind {
                category: "Apps".to_owned(),
                modifier: "SUPER".to_owned(),
                key: "A".to_owned(),
                description: "Abrir lanzador".to_owned(),
                kind: "exec".to_owned(),
            },
            Keybind {
                category: "Sistema".to_owned(),
                modifier: "SUPER".to_owned(),
                key: "L".to_owned(),
                description: "Bloquear pantalla".to_owned(),
                kind: "exec".to_owned(),
            },
        ];

        assert_eq!(keybind_categories(&keybinds), vec!["Apps", "Sistema"]);
        assert_eq!(filter_keybinds(&keybinds, None, ""), vec![0, 1, 2]);
        assert_eq!(filter_keybinds(&keybinds, Some("Sistema"), ""), vec![0, 2]);
        assert_eq!(filter_keybinds(&keybinds, None, "lanzador"), vec![1]);
        assert_eq!(
            filter_keybinds(&keybinds, Some("Apps"), "bloquear"),
            Vec::<usize>::new()
        );
    }

    #[test]
    fn binds_metrics_are_concentric_and_above_ironbar() {
        for (w, h) in [
            (1024.0, 768.0),
            (1366.0, 768.0),
            (1920.0, 1080.0),
            (2560.0, 1440.0),
            (3840.0, 2160.0),
        ] {
            let m = BindsMetrics::from_screen(w, h);
            assert!(
                (m.radius_inner - (m.radius_outer - m.frame_gap - m.outer_border).max(0.0)).abs()
                    < f32::EPSILON
            );
            assert!(
                (m.radius_control - (m.radius_inner - m.inner_pad - m.inner_border).max(0.0)).abs()
                    < f32::EPSILON
            );
            assert!(
                (m.radius_badge - (m.radius_control - m.row_pad - m.control_border).max(0.0)).abs()
                    < f32::EPSILON
            );
            assert!(m.bottom_margin >= 48.0);
            assert!(m.window_width <= w * 0.92);
            assert!(m.window_height + m.bottom_margin < h);
        }
    }
}
