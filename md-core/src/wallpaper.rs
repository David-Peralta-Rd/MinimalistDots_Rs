//! Fondos de pantalla: descubrimiento de imágenes, configuración de carpeta y modo
//! aleatorio, filtrado difuso y geometría adaptativa concéntrica.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Intervalo mínimo permitido para rotación aleatoria (minutos).
pub const MIN_INTERVAL_MINUTES: u32 = 1;
/// Intervalo máximo permitido para rotación aleatoria (minutos).
pub const MAX_INTERVAL_MINUTES: u32 = 1440;
/// Atajos rápidos de intervalo (minutos) mostrados en la barra inferior.
pub const INTERVAL_PRESETS: &[u32] = &[1, 5, 15, 30, 60];

/// Una imagen de fondo disponible.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wallpaper {
    pub name: String,
    pub path: PathBuf,
}

/// Extensiones de imagen reconocidas (sin el punto).
const EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp"];

fn default_interval_minutes() -> u32 {
    15
}

/// Configuración persistida en `~/.config/minimalistdots/wallpaper.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WallpaperConfig {
    /// Carpeta personalizada de fondos (vacía = `$XDG_PICTURES_DIR/wallpapers` o `~/multimedia/pictures/wallpapers`).
    #[serde(default)]
    pub folder: String,
    /// Si está activo, el servicio residente cambia de fondo automáticamente.
    #[serde(default)]
    pub random_enabled: bool,
    /// Intervalo en minutos entre cambios aleatorios.
    #[serde(default = "default_interval_minutes")]
    pub interval_minutes: u32,
}

impl Default for WallpaperConfig {
    fn default() -> Self {
        Self {
            folder: String::new(),
            random_enabled: false,
            interval_minutes: default_interval_minutes(),
        }
    }
}

impl WallpaperConfig {
    /// Parsea la configuración desde TOML; valores inválidos vuelven a valores seguros.
    pub fn parse(toml_text: &str) -> Self {
        let mut cfg: Self = toml::from_str(toml_text).unwrap_or_default();
        cfg.folder = cfg.folder.trim().to_owned();
        cfg.interval_minutes = cfg
            .interval_minutes
            .clamp(MIN_INTERVAL_MINUTES, MAX_INTERVAL_MINUTES);
        cfg
    }

    /// Serializa la configuración normalizada a TOML.
    pub fn to_toml_string(&self) -> String {
        let normalized = Self {
            folder: self.folder.trim().to_owned(),
            random_enabled: self.random_enabled,
            interval_minutes: self
                .interval_minutes
                .clamp(MIN_INTERVAL_MINUTES, MAX_INTERVAL_MINUTES),
        };
        toml::to_string_pretty(&normalized).unwrap_or_else(|_| {
            format!(
                "folder = {:?}\nrandom_enabled = {}\ninterval_minutes = {}\n",
                normalized.folder, normalized.random_enabled, normalized.interval_minutes
            )
        })
    }

    /// Resuelve la carpeta efectiva expandiendo `~` o usando la ubicación por defecto.
    pub fn resolve_folder(&self, home: Option<&Path>, xdg_pictures: Option<&Path>) -> PathBuf {
        let trimmed = self.folder.trim();
        if trimmed.is_empty() {
            return xdg_pictures
                .map(|p| p.join("wallpapers"))
                .or_else(|| home.map(|h| h.join("multimedia/pictures/wallpapers")))
                .unwrap_or_else(|| PathBuf::from("wallpapers"));
        }
        if trimmed == "~" {
            return home
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from("~"));
        }
        if let Some(rest) = trimmed.strip_prefix("~/")
            && let Some(h) = home
        {
            return h.join(rest);
        }
        PathBuf::from(trimmed)
    }

    /// Representación legible de la carpeta efectiva (compacta `$HOME` como `~`).
    pub fn display_folder(&self, home: Option<&Path>, xdg_pictures: Option<&Path>) -> String {
        let resolved = self.resolve_folder(home, xdg_pictures);
        if let Some(h) = home
            && let Ok(rel) = resolved.strip_prefix(h)
        {
            return if rel.as_os_str().is_empty() {
                "~".to_owned()
            } else {
                format!("~/{}", rel.display())
            };
        }
        resolved.display().to_string()
    }

    /// Ajusta el intervalo dentro de los límites permitidos.
    pub fn set_interval(&mut self, minutes: u32) {
        self.interval_minutes = minutes.clamp(MIN_INTERVAL_MINUTES, MAX_INTERVAL_MINUTES);
    }

    /// Incrementa o reduce el intervalo con pasos inteligentes (1m / 5m / 15m).
    pub fn adjust_interval(&mut self, increase: bool) {
        let cur = self
            .interval_minutes
            .clamp(MIN_INTERVAL_MINUTES, MAX_INTERVAL_MINUTES);
        let next = if increase {
            if cur < 5 {
                cur.saturating_add(1)
            } else if cur < 60 {
                cur.saturating_add(5)
            } else {
                cur.saturating_add(15)
            }
        } else if cur <= 5 {
            cur.saturating_sub(1)
        } else if cur <= 60 {
            cur.saturating_sub(5)
        } else {
            cur.saturating_sub(15)
        };
        self.set_interval(next);
    }
}

/// Descubre imágenes en `dir` (sin recursión), ordenadas por nombre.
///
/// Un directorio inexistente o ilegible devuelve una lista vacía.
pub fn discover_wallpapers(dir: &Path) -> Vec<Wallpaper> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut wallpapers: Vec<Wallpaper> = entries
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let path = entry.path();
            if !path.is_file() {
                return None;
            }
            let extension = path.extension()?.to_str()?.to_lowercase();
            if !EXTENSIONS.contains(&extension.as_str()) {
                return None;
            }
            let name = path.file_name()?.to_str()?.to_owned();
            Some(Wallpaper { name, path })
        })
        .collect();

    wallpapers.sort_by_key(|wallpaper| wallpaper.name.to_lowercase());
    wallpapers
}

/// Filtra fondos por búsqueda difusa/subcadena devolviendo sus índices ordenados.
pub fn filter_wallpapers(items: &[Wallpaper], query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return (0..items.len()).collect();
    }

    let mut hits: Vec<(u8, usize)> = items
        .iter()
        .enumerate()
        .filter_map(|(idx, item)| {
            let s = crate::fuzzy::score(&q, &item.name)
                .or_else(|| item.name.to_lowercase().contains(&q).then_some(3))?;
            Some((s, idx))
        })
        .collect();

    hits.sort_unstable();
    hits.into_iter().map(|(_, idx)| idx).collect()
}

/// Elige un fondo aleatorio evitando repetir `current` cuando hay más de una opción.
pub fn pick_random_wallpaper<'a>(
    items: &'a [Wallpaper],
    current: Option<&Path>,
    seed: u64,
) -> Option<&'a Wallpaper> {
    if items.is_empty() {
        return None;
    }
    if items.len() == 1 {
        return items.first();
    }

    let mut z = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    let mixed = z ^ (z >> 31);

    let candidates: Vec<usize> = match current {
        Some(cur) => {
            let filtered: Vec<usize> = items
                .iter()
                .enumerate()
                .filter(|(_, item)| item.path.as_path() != cur)
                .map(|(idx, _)| idx)
                .collect();
            if filtered.is_empty() {
                (0..items.len()).collect()
            } else {
                filtered
            }
        }
        None => (0..items.len()).collect(),
    };

    let chosen = candidates[(mixed as usize) % candidates.len()];
    items.get(chosen)
}

/// Geometría adaptativa y concéntrica para el selector centrado de fondos:
/// `R_int = max(0, R_ext - P - B)` en cada nivel anidado.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WallpaperMetrics {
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
    pub radius_thumb: f32,
    pub window_width: f32,
    pub window_height: f32,
    pub header_height: f32,
    pub search_height: f32,
    pub controls_height: f32,
    pub footer_height: f32,
    pub row_height: f32,
    pub thumb_width: f32,
    pub thumb_height: f32,
    pub list_width: f32,
    pub list_height: f32,
    pub body_height: f32,
    pub font_size_title: f32,
    pub font_size_normal: f32,
    pub font_size_small: f32,
    pub visible_rows: usize,
}

impl WallpaperMetrics {
    /// Calcula medidas proporcionales a la pantalla evitando desbordes en cualquier resolución.
    pub fn from_screen(screen_w: f32, screen_h: f32) -> Self {
        let w = screen_w.max(640.0);
        let h = screen_h.max(480.0);

        let outer_border = 1.0_f32;
        let inner_border = 1.0_f32;
        let control_border = 1.0_f32;

        let frame_gap = (h * 0.0055).round().clamp(4.0, 10.0);
        let inner_pad = (h * 0.011).round().clamp(8.0, 20.0);
        let card_pad = (h * 0.0055).round().clamp(4.0, 12.0);
        let section_gap = (h * 0.009).round().clamp(6.0, 16.0);
        let row_gap = (h * 0.0055).round().clamp(4.0, 10.0);

        let radius_outer = (h * 0.0222).round().clamp(18.0, 42.0);
        let radius_inner = (radius_outer - frame_gap - outer_border).max(0.0);
        let radius_control = (radius_inner - inner_pad - inner_border).max(0.0);
        let radius_thumb = (radius_control - card_pad - control_border).max(0.0);

        let window_width = (w * 0.64)
            .round()
            .clamp(600.0, 1280.0)
            .min((w * 0.92).floor());
        let header_height = (h * 0.036).round().clamp(30.0, 52.0);
        let search_height = (h * 0.034).round().clamp(28.0, 48.0);
        let controls_height = (h * 0.036).round().clamp(30.0, 50.0);
        let footer_height = (h * 0.022).round().clamp(18.0, 34.0);
        let row_height = (h * 0.060).round().clamp(48.0, 88.0);
        let thumb_height = (row_height - 2.0 * (card_pad + control_border)).max(28.0);
        let thumb_width = (thumb_height * 1.65).round();
        let font_size_title = (h * 0.015).round().clamp(13.0, 24.0);
        let font_size_normal = (h * 0.0125).round().clamp(11.0, 20.0);
        let font_size_small = (h * 0.0106).round().clamp(9.5, 17.0);

        let chrome_x = 2.0 * (frame_gap + outer_border + inner_pad + inner_border);
        let inner_w = (window_width - chrome_x).max(480.0);
        let list_width = (inner_w * 0.40).round().clamp(220.0, 460.0);

        let chrome_y = 2.0 * (frame_gap + outer_border + inner_pad + inner_border);
        let target_h = (h * 0.66)
            .round()
            .clamp(420.0, 840.0)
            .min((h * 0.88).floor());
        let fixed_y =
            chrome_y + header_height + controls_height + footer_height + section_gap * 3.0;
        let avail_body_h = (target_h - fixed_y).max(search_height + section_gap + row_height * 3.0);
        let avail_list_h = (avail_body_h - search_height - section_gap).max(row_height * 3.0);
        let visible_rows =
            (((avail_list_h + row_gap) / (row_height + row_gap)).floor() as usize).clamp(3, 9);

        let list_height =
            (visible_rows as f32) * row_height + (visible_rows.saturating_sub(1) as f32) * row_gap;
        let body_height = search_height + section_gap + list_height;
        let window_height = (fixed_y + body_height).round();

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
            radius_thumb,
            window_width,
            window_height,
            header_height,
            search_height,
            controls_height,
            footer_height,
            row_height,
            thumb_width,
            thumb_height,
            list_width,
            list_height,
            body_height,
            font_size_title,
            font_size_normal,
            font_size_small,
            visible_rows,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::TempDir;

    #[test]
    fn discovers_images_sorted_and_skips_others() -> Result<(), Box<dyn std::error::Error>> {
        let dir = TempDir::new("wallpapers")?;
        let root = dir.path();
        std::fs::write(root.join("b.png"), b"png")?;
        std::fs::write(root.join("a.JPG"), b"jpg")?;
        std::fs::write(root.join("c.txt"), b"txt")?;
        std::fs::write(root.join("d.jpeg"), b"jpeg")?;
        std::fs::write(root.join("f.webp"), b"webp")?;
        std::fs::create_dir_all(root.join("sub"))?;
        std::fs::write(root.join("sub/e.png"), b"png")?;

        let wallpapers = discover_wallpapers(root);
        let names: Vec<&str> = wallpapers.iter().map(|w| w.name.as_str()).collect();
        // Solo imágenes del nivel superior, ordenadas sin distinguir mayúsculas.
        assert_eq!(names, vec!["a.JPG", "b.png", "d.jpeg", "f.webp"]);
        assert_eq!(wallpapers[0].path, root.join("a.JPG"));
        Ok(())
    }

    #[test]
    fn empty_for_missing_dir() {
        assert!(discover_wallpapers(Path::new("/no/existe")).is_empty());
    }

    #[test]
    fn config_roundtrips_and_clamps_interval() {
        let raw = r#"
folder = "  ~/Pictures/walls  "
random_enabled = true
interval_minutes = 0
"#;
        let mut cfg = WallpaperConfig::parse(raw);
        assert_eq!(cfg.folder, "~/Pictures/walls");
        assert!(cfg.random_enabled);
        assert_eq!(cfg.interval_minutes, MIN_INTERVAL_MINUTES);

        cfg.adjust_interval(true);
        assert_eq!(cfg.interval_minutes, 2);
        cfg.set_interval(5);
        cfg.adjust_interval(true);
        assert_eq!(cfg.interval_minutes, 10);
        cfg.set_interval(60);
        cfg.adjust_interval(true);
        assert_eq!(cfg.interval_minutes, 75);
        cfg.adjust_interval(false);
        assert_eq!(cfg.interval_minutes, 60);
        cfg.set_interval(9999);
        assert_eq!(cfg.interval_minutes, MAX_INTERVAL_MINUTES);

        let serialized = cfg.to_toml_string();
        let reparsed = WallpaperConfig::parse(&serialized);
        assert_eq!(reparsed, cfg);

        let fallback = WallpaperConfig::parse("invalid = [toml");
        assert_eq!(fallback, WallpaperConfig::default());
    }

    #[test]
    fn config_resolves_and_compacts_folder() {
        let home = Path::new("/home/ana");
        let pics = Path::new("/home/ana/Pics");
        let def = WallpaperConfig::default();
        assert_eq!(
            def.resolve_folder(Some(home), Some(pics)),
            pics.join("wallpapers")
        );
        assert_eq!(
            def.display_folder(Some(home), Some(pics)),
            "~/Pics/wallpapers"
        );
        assert_eq!(
            def.resolve_folder(Some(home), None),
            home.join("multimedia/pictures/wallpapers")
        );

        let custom = WallpaperConfig {
            folder: "~/wall".to_owned(),
            ..Default::default()
        };
        assert_eq!(
            custom.resolve_folder(Some(home), Some(pics)),
            home.join("wall")
        );
        assert_eq!(custom.display_folder(Some(home), Some(pics)), "~/wall");

        let tilde = WallpaperConfig {
            folder: "~".to_owned(),
            ..Default::default()
        };
        assert_eq!(tilde.resolve_folder(Some(home), None), home);
        assert_eq!(tilde.display_folder(Some(home), None), "~");

        let abs = WallpaperConfig {
            folder: "/opt/walls".to_owned(),
            ..Default::default()
        };
        assert_eq!(
            abs.resolve_folder(Some(home), None),
            PathBuf::from("/opt/walls")
        );
        assert_eq!(abs.display_folder(Some(home), None), "/opt/walls");
    }

    #[test]
    fn filter_wallpapers_matches_fuzzy_and_preserves_order() {
        let items = vec![
            Wallpaper {
                name: "sunset_beach.jpg".to_owned(),
                path: PathBuf::from("/w/sunset_beach.jpg"),
            },
            Wallpaper {
                name: "mountain_night.png".to_owned(),
                path: PathBuf::from("/w/mountain_night.png"),
            },
            Wallpaper {
                name: "night_city.webp".to_owned(),
                path: PathBuf::from("/w/night_city.webp"),
            },
        ];

        assert_eq!(filter_wallpapers(&items, ""), vec![0, 1, 2]);
        assert_eq!(filter_wallpapers(&items, "night"), vec![2, 1]);
        assert_eq!(filter_wallpapers(&items, "zzz"), Vec::<usize>::new());
    }

    #[test]
    fn pick_random_wallpaper_avoids_current_when_possible() {
        let items = vec![
            Wallpaper {
                name: "a.jpg".to_owned(),
                path: PathBuf::from("/w/a.jpg"),
            },
            Wallpaper {
                name: "b.jpg".to_owned(),
                path: PathBuf::from("/w/b.jpg"),
            },
            Wallpaper {
                name: "c.jpg".to_owned(),
                path: PathBuf::from("/w/c.jpg"),
            },
        ];

        assert_eq!(pick_random_wallpaper(&[], None, 1), None);
        assert_eq!(
            pick_random_wallpaper(&items[..1], Some(Path::new("/w/a.jpg")), 1),
            items.first()
        );
        for seed in 0..32 {
            let picked = pick_random_wallpaper(&items, Some(Path::new("/w/b.jpg")), seed);
            assert!(picked.is_some());
            assert_ne!(
                picked.map(|w| w.path.as_path()),
                Some(Path::new("/w/b.jpg"))
            );
        }
    }

    #[test]
    fn wallpaper_metrics_are_concentric_and_fit_screens() {
        for (w, h) in [
            (1024.0, 768.0),
            (1366.0, 768.0),
            (1920.0, 1080.0),
            (2560.0, 1440.0),
            (3840.0, 2160.0),
        ] {
            let m = WallpaperMetrics::from_screen(w, h);
            assert!(
                (m.radius_inner - (m.radius_outer - m.frame_gap - m.outer_border).max(0.0)).abs()
                    < f32::EPSILON
            );
            assert!(
                (m.radius_control - (m.radius_inner - m.inner_pad - m.inner_border).max(0.0)).abs()
                    < f32::EPSILON
            );
            assert!(
                (m.radius_thumb - (m.radius_control - m.card_pad - m.control_border).max(0.0))
                    .abs()
                    < f32::EPSILON
            );
            assert!(m.window_width <= w * 0.92);
            assert!(m.window_height <= h * 0.92);
            assert!(m.list_width < m.window_width);
        }
    }
}
