//! Subcomando `wallpaper`: selector centrado de fondos de pantalla en GPUI (`LayerShell`).
//!
//! Incluye buscador difuso, vista previa grande al pasar el mouse (con caché
//! asíncrona en dos tamaños), carpeta configurable y modo aleatorio cada X minutos
//! gestionado por el demonio residente unificado (`crate::ui_host`).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::{
    AppContext, AsyncApp, Bounds, Context, FocusHandle, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ObjectFit, ParentElement, Render, ScrollDelta,
    ScrollEvent, StatefulInteractiveElement, Styled, StyledImage, Window,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, div, img,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point, px, size,
};
use md_core::{
    INTERVAL_PRESETS, ListViewport, Wallpaper, WallpaperConfig, WallpaperMetrics,
    discover_wallpapers, filter_wallpapers, pick_random_wallpaper,
};
use serde_json::json;

use crate::gpui_theme::GpuiTheme;
use crate::i18n::Texts;
use crate::ui_host::{self, HostState};

const THUMB_MAX_W: u32 = 240;
const THUMB_MAX_H: u32 = 150;
const PREVIEW_MAX_W: u32 = 960;
const PREVIEW_MAX_H: u32 = 540;

/// Punto de entrada de `md wallpaper`: alterna el selector centrado en el demonio GPUI.
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    ui_host::trigger_or_spawn("wallpaper:toggle", "wallpaper")
}

/// Aplica un fondo a partir de su ruta (CLI `--apply`).
pub fn apply_path(path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    apply(path)?;
    Ok(())
}

/// Aplica un fondo aleatorio desde la carpeta configurada (CLI `--random`).
pub fn apply_random() -> Result<(), Box<dyn std::error::Error>> {
    let _ = apply_random_from_config();
    Ok(())
}

/// Imprime la lista de fondos en JSON (compatibilidad CLI `--json`).
pub fn list_json() -> Result<(), Box<dyn std::error::Error>> {
    let texts = Texts::load();
    let cfg = load_config();
    let dir = resolved_wallpaper_dir(&cfg);
    let _ = fs::create_dir_all(&dir);
    let wallpapers = discover_wallpapers(&dir);
    let items: Vec<_> = wallpapers
        .iter()
        .map(|wallpaper| {
            json!({
                "name": wallpaper.name,
                "path": wallpaper.path.to_string_lossy(),
                "thumb": crate::util::thumbnail(&wallpaper.path.to_string_lossy()),
            })
        })
        .collect();
    let out = json!({
        "title": texts.t("escritorio.fondo_pantalla"),
        "search": texts.t("escritorio.buscar_fondo"),
        "items": items,
    });
    println!("{}", serde_json::to_string(&out)?);
    Ok(())
}

/// Ruta del archivo de configuración (`~/.config/minimalistdots/wallpaper.toml`).
pub(crate) fn config_path() -> PathBuf {
    crate::i18n::minimalistdots_dir().join("wallpaper.toml")
}

/// Fecha de modificación de `wallpaper.toml` para recarga reactiva en el demonio.
pub(crate) fn config_mtime() -> Option<SystemTime> {
    fs::metadata(config_path())
        .ok()
        .and_then(|meta| meta.modified().ok())
}

/// Carga la configuración guardada o devuelve valores por defecto seguros.
pub(crate) fn load_config() -> WallpaperConfig {
    let Ok(raw) = fs::read_to_string(config_path()) else {
        return WallpaperConfig::default();
    };
    WallpaperConfig::parse(&raw)
}

/// Guarda la configuración de fondos en disco de forma atómica.
pub(crate) fn save_config(cfg: &WallpaperConfig) {
    let path = config_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("toml.tmp");
    if fs::write(&tmp, cfg.to_toml_string()).is_ok() {
        let _ = fs::rename(&tmp, &path);
    }
}

/// Resuelve la carpeta efectiva de fondos según `cfg` y el entorno del usuario.
pub(crate) fn resolved_wallpaper_dir(cfg: &WallpaperConfig) -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let xdg_pictures = std::env::var_os("XDG_PICTURES_DIR").map(PathBuf::from);
    cfg.resolve_folder(home.as_deref(), xdg_pictures.as_deref())
}

fn display_wallpaper_dir(cfg: &WallpaperConfig) -> String {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let xdg_pictures = std::env::var_os("XDG_PICTURES_DIR").map(PathBuf::from);
    cfg.display_folder(home.as_deref(), xdg_pictures.as_deref())
}

/// Ruta del archivo de estado (`~/.cache/hypr/current_wallpaper`).
fn state_file() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache/hypr/current_wallpaper"))
}

/// Lee el fondo aplicado actualmente desde la caché de Hyprland.
pub(crate) fn current_wallpaper() -> Option<PathBuf> {
    let raw = fs::read_to_string(state_file()?).ok()?;
    let line = raw.lines().next()?.trim();
    if line.is_empty() {
        None
    } else {
        Some(PathBuf::from(line))
    }
}

/// Aplica el fondo con `hyprpaper` y persiste su ruta en caché.
fn apply(path: &Path) -> Result<(), std::io::Error> {
    // `,ruta,fill`: monitor vacío = todos los monitores.
    let target = format!(",{},fill", path.display());
    let status = Command::new("hyprctl")
        .args(["hyprpaper", "wallpaper", &target])
        .status()?;
    if !status.success() {
        return Err(std::io::Error::other("hyprpaper no pudo aplicar el fondo"));
    }

    if let Some(state) = state_file() {
        if let Some(parent) = state.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(state, path.to_string_lossy().as_bytes());
    }
    Ok(())
}

fn random_seed() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    nanos ^ u64::from(std::process::id()).rotate_left(17)
}

/// Selecciona y aplica un fondo aleatorio según la configuración actual.
pub(crate) fn apply_random_from_config() -> Option<PathBuf> {
    let cfg = load_config();
    let dir = resolved_wallpaper_dir(&cfg);
    let wallpapers = discover_wallpapers(&dir);
    let current = current_wallpaper();
    let picked = pick_random_wallpaper(&wallpapers, current.as_deref(), random_seed())?;
    if apply(&picked.path).is_ok() {
        Some(picked.path.clone())
    } else {
        None
    }
}

fn cache_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))
        .map(|base| base.join("md").join("wallpaper-cache"))
}

fn fnv1a_update(hash: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *hash ^= u64::from(b);
        *hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
}

fn fnv1a_image_hash(path: &Path) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    fnv1a_update(&mut hash, path.as_os_str().as_encoded_bytes());
    if let Ok(meta) = fs::metadata(path) {
        fnv1a_update(&mut hash, &meta.len().to_le_bytes());
        if let Ok(mtime) = meta.modified()
            && let Ok(dur) = mtime.duration_since(UNIX_EPOCH)
        {
            fnv1a_update(&mut hash, &dur.as_secs().to_le_bytes());
            fnv1a_update(&mut hash, &dur.subsec_nanos().to_le_bytes());
        }
    }
    hash
}

fn save_jpeg_atomic(img: &image::RgbImage, dest: &Path) -> bool {
    let tmp = dest.with_extension("jpg.tmp");
    if img
        .save_with_format(&tmp, image::ImageFormat::Jpeg)
        .is_err()
    {
        let _ = fs::remove_file(&tmp);
        return false;
    }
    if fs::rename(&tmp, dest).is_err() {
        let _ = fs::remove_file(&tmp);
        return false;
    }
    true
}

/// Decodifica la imagen original UNA sola vez y genera vista previa + miniatura en caché.
/// Devuelve `true` solo si generó al menos un archivo nuevo; si ambos existían no reprocesa.
fn generate_cached_pair(source: &Path, thumb_dest: &Path, preview_dest: &Path) -> bool {
    let have_thumb = thumb_dest.is_file();
    let have_preview = preview_dest.is_file();
    if have_thumb && have_preview {
        return false;
    }
    if let Some(parent) = preview_dest.parent()
        && fs::create_dir_all(parent).is_err()
    {
        return false;
    }
    if let Some(parent) = thumb_dest.parent()
        && fs::create_dir_all(parent).is_err()
    {
        return false;
    }
    let Ok(reader) = image::ImageReader::open(source) else {
        return false;
    };
    let Ok(reader) = reader.with_guessed_format() else {
        return false;
    };
    let Ok(decoded) = reader.decode() else {
        return false;
    };

    let preview = decoded.thumbnail(PREVIEW_MAX_W, PREVIEW_MAX_H);
    let mut wrote = false;
    if !have_preview && save_jpeg_atomic(&preview.to_rgb8(), preview_dest) {
        wrote = true;
    }
    if !have_thumb {
        let thumb = preview.thumbnail(THUMB_MAX_W, THUMB_MAX_H);
        if save_jpeg_atomic(&thumb.to_rgb8(), thumb_dest) {
            wrote = true;
        }
    }
    wrote
}

struct CachedImages {
    thumb: PathBuf,
    preview: PathBuf,
    thumb_ready: bool,
    preview_ready: bool,
}

fn build_cache_index(wallpapers: &[Wallpaper]) -> HashMap<PathBuf, CachedImages> {
    let Some(dir) = cache_dir() else {
        return HashMap::new();
    };
    let mut index = HashMap::with_capacity(wallpapers.len());
    for item in wallpapers {
        let key = fnv1a_image_hash(&item.path);
        let thumb = dir.join(format!("sm-{key:016x}.jpg"));
        let preview = dir.join(format!("lg-{key:016x}.jpg"));
        let thumb_ready = thumb.is_file();
        let preview_ready = preview.is_file();
        index.insert(
            item.path.clone(),
            CachedImages {
                thumb,
                preview,
                thumb_ready,
                preview_ready,
            },
        );
    }
    index
}

/// Abre la ventana `LayerShell` centrada del selector de fondos dentro del demonio GPUI.
pub(crate) async fn open_window(
    cx: &mut AsyncApp,
    state: &HostState,
) -> Option<WindowHandle<WallpaperView>> {
    let monitor = ui_host::focused_monitor_geometry();
    let (display_id, screen_w, screen_h) =
        cx.update(|cx| ui_host::resolve_target_display(cx, monitor));
    let metrics = WallpaperMetrics::from_screen(screen_w, screen_h);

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
        app_id: Some("md.wallpaper".to_owned()),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: "md.wallpaper".to_owned(),
            layer: Layer::Overlay,
            anchor: Anchor::empty(),
            exclusive_zone: None,
            exclusive_edge: None,
            margin: None,
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
        }),
        ..Default::default()
    };

    let task = cx.update(|cx| {
        cx.open_window(options, move |window, cx| {
            cx.new(|cx| WallpaperView::new(theme, metrics, texts, window, cx))
        })
    });

    task.await.ok()
}

/// Vista principal del selector de fondos con buscador, vista previa grande y modo aleatorio.
pub(crate) struct WallpaperView {
    config: WallpaperConfig,
    folder_input: String,
    editing_folder: bool,
    wallpapers: Vec<Wallpaper>,
    filtered: Vec<usize>,
    viewport: ListViewport,
    query: String,
    current_applied: Option<PathBuf>,
    cache: HashMap<PathBuf, CachedImages>,
    pending_cache: HashSet<PathBuf>,
    status_msg: Option<(String, bool, Instant)>,
    theme: GpuiTheme,
    metrics: WallpaperMetrics,
    texts: Texts,
    focus_handle: FocusHandle,
}

impl WallpaperView {
    fn new(
        theme: GpuiTheme,
        metrics: WallpaperMetrics,
        texts: Texts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        let config = load_config();
        let dir = resolved_wallpaper_dir(&config);
        if config.folder.is_empty() {
            let _ = fs::create_dir_all(&dir);
        }
        let folder_input = display_wallpaper_dir(&config);
        let wallpapers = discover_wallpapers(&dir);
        let cache = build_cache_index(&wallpapers);
        let filtered = filter_wallpapers(&wallpapers, "");
        let current_applied = current_wallpaper();

        let mut viewport = ListViewport::new();
        if let Some(ref applied) = current_applied
            && let Some(pos) = filtered
                .iter()
                .position(|&idx| wallpapers.get(idx).is_some_and(|w| &w.path == applied))
        {
            viewport.select(pos, filtered.len(), metrics.visible_rows);
        }

        let mut view = Self {
            config,
            folder_input,
            editing_folder: false,
            wallpapers,
            filtered,
            viewport,
            query: String::new(),
            current_applied,
            cache,
            pending_cache: HashSet::new(),
            status_msg: None,
            theme,
            metrics,
            texts,
            focus_handle,
        };
        view.ensure_visible_thumbs(cx);
        view.ensure_selected_preview(cx);
        view
    }

    fn selected_wallpaper(&self) -> Option<&Wallpaper> {
        let &idx = self.filtered.get(self.viewport.selected())?;
        self.wallpapers.get(idx)
    }

    fn request_cache_for(&mut self, source: PathBuf, cx: &mut Context<Self>) {
        let Some(entry) = self.cache.get(&source) else {
            return;
        };
        if (entry.thumb_ready && entry.preview_ready) || self.pending_cache.contains(&source) {
            return;
        }
        let thumb_dest = entry.thumb.clone();
        let preview_dest = entry.preview.clone();
        let key = source.clone();
        self.pending_cache.insert(key.clone());

        cx.spawn(async move |this, cx| {
            let wrote = cx
                .background_executor()
                .spawn(async move { generate_cached_pair(&source, &thumb_dest, &preview_dest) })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.pending_cache.remove(&key);
                if let Some(entry) = view.cache.get_mut(&key) {
                    let prev_ready = (entry.thumb_ready, entry.preview_ready);
                    entry.thumb_ready = entry.thumb.is_file();
                    entry.preview_ready = entry.preview.is_file();
                    if wrote || (entry.thumb_ready, entry.preview_ready) != prev_ready {
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn ensure_visible_thumbs(&mut self, cx: &mut Context<Self>) {
        let range = self
            .viewport
            .visible_range(self.filtered.len(), self.metrics.visible_rows);
        let paths: Vec<PathBuf> = range
            .filter_map(|pos| self.filtered.get(pos))
            .filter_map(|&idx| self.wallpapers.get(idx))
            .map(|item| item.path.clone())
            .collect();
        for path in paths {
            self.request_cache_for(path, cx);
        }
    }

    fn ensure_selected_preview(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.selected_wallpaper().map(|item| item.path.clone()) else {
            return;
        };
        self.request_cache_for(path, cx);
    }

    fn set_status(&mut self, msg: String, ok: bool, cx: &mut Context<Self>) {
        self.status_msg = Some((msg, ok, Instant::now()));
        cx.notify();
    }

    fn refilter(&mut self, cx: &mut Context<Self>) {
        self.filtered = filter_wallpapers(&self.wallpapers, &self.query);
        self.viewport.reset();
        self.ensure_visible_thumbs(cx);
        self.ensure_selected_preview(cx);
        cx.notify();
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self
            .viewport
            .move_selection(delta, self.filtered.len(), self.metrics.visible_rows)
        {
            self.ensure_visible_thumbs(cx);
            self.ensure_selected_preview(cx);
            cx.notify();
        }
    }

    fn apply_wallpaper(&mut self, path: PathBuf, random_feedback: bool, cx: &mut Context<Self>) {
        let ok_msg = if random_feedback {
            self.texts.t("escritorio.wp_aleatorio_aplicado")
        } else {
            self.texts.t("escritorio.wp_aplicado")
        };
        let err_msg = self.texts.t("escritorio.wp_error_aplicar");
        let applied_path = path.clone();

        cx.spawn(async move |this, cx| {
            let ok = cx
                .background_executor()
                .spawn(async move { apply(&path).is_ok() })
                .await;
            let _ = this.update(cx, |view, cx| {
                if ok {
                    view.current_applied = Some(applied_path);
                    view.set_status(ok_msg, true, cx);
                } else {
                    view.set_status(err_msg, false, cx);
                }
            });
        })
        .detach();
    }

    fn apply_selected(&mut self, cx: &mut Context<Self>) {
        if let Some(item) = self.selected_wallpaper() {
            let path = item.path.clone();
            self.apply_wallpaper(path, false, cx);
        }
    }

    fn apply_random_now(&mut self, cx: &mut Context<Self>) {
        let Some(picked) = pick_random_wallpaper(
            &self.wallpapers,
            self.current_applied.as_deref(),
            random_seed(),
        )
        .cloned() else {
            return;
        };
        if let Some(pos) = self.filtered.iter().position(|&idx| {
            self.wallpapers
                .get(idx)
                .is_some_and(|w| w.path == picked.path)
        }) {
            self.viewport
                .select(pos, self.filtered.len(), self.metrics.visible_rows);
            self.ensure_visible_thumbs(cx);
            self.ensure_selected_preview(cx);
        }
        self.apply_wallpaper(picked.path, true, cx);
    }

    fn toggle_random_mode(&mut self, cx: &mut Context<Self>) {
        self.config.random_enabled = !self.config.random_enabled;
        save_config(&self.config);
        cx.notify();
    }

    fn set_interval(&mut self, minutes: u32, cx: &mut Context<Self>) {
        self.config.set_interval(minutes);
        save_config(&self.config);
        cx.notify();
    }

    fn adjust_interval(&mut self, increase: bool, cx: &mut Context<Self>) {
        self.config.adjust_interval(increase);
        save_config(&self.config);
        cx.notify();
    }

    fn toggle_folder_editor(&mut self, cx: &mut Context<Self>) {
        self.editing_folder = !self.editing_folder;
        if self.editing_folder {
            self.folder_input = display_wallpaper_dir(&self.config);
        }
        cx.notify();
    }

    fn commit_folder_edit(&mut self, cx: &mut Context<Self>) {
        let candidate = WallpaperConfig {
            folder: self.folder_input.trim().to_owned(),
            ..self.config.clone()
        };
        let resolved = resolved_wallpaper_dir(&candidate);
        if !resolved.is_dir() {
            let msg = self.texts.t("escritorio.wp_carpeta_invalida");
            self.set_status(msg, false, cx);
            return;
        }
        self.config.folder = candidate.folder;
        save_config(&self.config);
        self.folder_input = display_wallpaper_dir(&self.config);
        self.editing_folder = false;
        self.wallpapers = discover_wallpapers(&resolved);
        self.cache = build_cache_index(&self.wallpapers);
        self.pending_cache.clear();
        self.query.clear();
        self.filtered = filter_wallpapers(&self.wallpapers, "");
        self.viewport.reset();
        self.ensure_visible_thumbs(cx);
        self.ensure_selected_preview(cx);
        let msg = self.texts.t("escritorio.wp_carpeta_guardada");
        self.set_status(msg, true, cx);
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let key = ks.key.as_str();
        let ctrl = ks.modifiers.control;
        let alt = ks.modifiers.alt;
        let platform = ks.modifiers.platform;

        if self.editing_folder {
            if key.eq_ignore_ascii_case("escape") {
                self.editing_folder = false;
                self.folder_input = display_wallpaper_dir(&self.config);
                cx.notify();
                return;
            }
            if key.eq_ignore_ascii_case("enter") || key.eq_ignore_ascii_case("return") {
                self.commit_folder_edit(cx);
                return;
            }
            if key.eq_ignore_ascii_case("backspace") {
                if ctrl {
                    self.folder_input.clear();
                } else {
                    self.folder_input.pop();
                }
                cx.notify();
                return;
            }
            if ctrl && key.eq_ignore_ascii_case("u") {
                self.folder_input.clear();
                cx.notify();
                return;
            }
            if ctrl && key.eq_ignore_ascii_case("v") {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    let single: String = text.chars().filter(|&c| c != '\n' && c != '\r').collect();
                    if !single.is_empty() {
                        self.folder_input.push_str(&single);
                        cx.notify();
                    }
                }
                return;
            }
            if ctrl && key.eq_ignore_ascii_case("f") {
                self.editing_folder = false;
                self.folder_input = display_wallpaper_dir(&self.config);
                cx.notify();
                return;
            }
            if ctrl || alt || platform {
                return;
            }
            if key.eq_ignore_ascii_case("space") {
                self.folder_input.push(' ');
                cx.notify();
                return;
            }
            if let Some(text) = ks.key_char.as_deref() {
                let mut changed = false;
                for ch in text.chars() {
                    if !ch.is_control() {
                        self.folder_input.push(ch);
                        changed = true;
                    }
                }
                if changed {
                    cx.notify();
                }
            }
            return;
        }

        if key.eq_ignore_ascii_case("escape") {
            window.remove_window();
            return;
        }
        if ctrl && key.eq_ignore_ascii_case("r") {
            self.apply_random_now(cx);
            return;
        }
        if ctrl && key.eq_ignore_ascii_case("m") {
            self.toggle_random_mode(cx);
            return;
        }
        if ctrl && key.eq_ignore_ascii_case("f") {
            self.toggle_folder_editor(cx);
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
                self.ensure_visible_thumbs(cx);
                self.ensure_selected_preview(cx);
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
                self.ensure_visible_thumbs(cx);
                self.ensure_selected_preview(cx);
                cx.notify();
            }
            return;
        }
        if key.eq_ignore_ascii_case("enter") || key.eq_ignore_ascii_case("return") {
            self.apply_selected(cx);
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
                let single: String = text.chars().filter(|&c| c != '\n' && c != '\r').collect();
                if !single.is_empty() {
                    self.query.push_str(&single);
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
            self.ensure_visible_thumbs(cx);
            self.ensure_selected_preview(cx);
            cx.notify();
        }
    }
}

impl Render for WallpaperView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let m = self.metrics;
        let t = self.theme;
        let total = self.filtered.len();
        let selected = self.viewport.selected();
        let range = self.viewport.visible_range(total, m.visible_rows);

        let folder_label = display_wallpaper_dir(&self.config);
        let counter = if total == 0 {
            "0/0".to_owned()
        } else {
            format!("{}/{}", selected + 1, total)
        };

        let folder_control = if self.editing_folder {
            div()
                .flex()
                .flex_row()
                .items_center()
                .flex_1()
                .min_w_0()
                .h_full()
                .px(px(m.card_pad * 1.4))
                .gap(px(m.row_gap))
                .rounded(px(m.radius_control))
                .bg(t.search_bg)
                .border_1()
                .border_color(t.search_border)
                .child(
                    div()
                        .text_size(px(m.font_size_small))
                        .text_color(t.subtext)
                        .child("📁"),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(m.font_size_small))
                                .text_color(if self.folder_input.is_empty() {
                                    t.subtext
                                } else {
                                    t.text
                                })
                                .truncate()
                                .child(if self.folder_input.is_empty() {
                                    self.texts.t("escritorio.wp_carpeta_placeholder")
                                } else {
                                    self.folder_input.clone()
                                }),
                        )
                        .child(
                            div()
                                .ml(px(1.0))
                                .w(px(1.5))
                                .h(px(m.font_size_small * 1.15))
                                .bg(t.cursor),
                        ),
                )
                .child(
                    div()
                        .id("wp-folder-save")
                        .px(px(m.card_pad * 1.2))
                        .py(px(2.0))
                        .rounded(px(m.radius_thumb))
                        .bg(t.slot_active_bg)
                        .border_1()
                        .border_color(t.slot_active_border)
                        .text_size(px(m.font_size_small * 0.92))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text)
                        .whitespace_nowrap()
                        .on_click(cx.listener(|view, _ev, _win, cx| {
                            view.commit_folder_edit(cx);
                        }))
                        .child("✓"),
                )
                .into_any_element()
        } else {
            div()
                .id("wp-folder-pill")
                .flex()
                .flex_row()
                .items_center()
                .flex_1()
                .min_w_0()
                .h_full()
                .px(px(m.card_pad * 1.4))
                .gap(px(m.row_gap))
                .rounded(px(m.radius_control))
                .bg(t.slot_idle_bg)
                .border_1()
                .border_color(t.slot_idle_border)
                .hover(move |s| s.bg(t.slot_hover_bg).border_color(t.slot_hover_border))
                .on_click(cx.listener(|view, _ev, _win, cx| {
                    view.toggle_folder_editor(cx);
                }))
                .child(
                    div()
                        .text_size(px(m.font_size_small))
                        .text_color(t.subtext)
                        .child("📁"),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(m.font_size_small))
                        .text_color(t.subtext)
                        .truncate()
                        .child(folder_label),
                )
                .into_any_element()
        };

        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .h(px(m.header_height))
            .gap(px(m.section_gap))
            .child(
                div()
                    .text_size(px(m.font_size_title))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.text)
                    .whitespace_nowrap()
                    .child(self.texts.t("escritorio.fondo_pantalla")),
            )
            .child(folder_control)
            .child(
                div()
                    .id("wp-random-now")
                    .h_full()
                    .px(px(m.inner_pad * 0.9))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(m.radius_control))
                    .border_1()
                    .bg(t.slot_idle_bg)
                    .border_color(t.slot_idle_border)
                    .text_size(px(m.font_size_small))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(t.text)
                    .whitespace_nowrap()
                    .hover(move |s| s.bg(t.slot_hover_bg).border_color(t.slot_hover_border))
                    .on_click(cx.listener(|view, _ev, _win, cx| {
                        view.apply_random_now(cx);
                    }))
                    .child(self.texts.t("escritorio.wp_aleatorio_ahora")),
            )
            .child(
                div()
                    .id("wp-close")
                    .w(px(m.header_height))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(m.radius_control))
                    .border_1()
                    .bg(t.slot_idle_bg)
                    .border_color(t.slot_idle_border)
                    .text_size(px(m.font_size_normal))
                    .text_color(t.subtext)
                    .hover(move |s| s.bg(t.danger_bg).border_color(t.danger_border))
                    .on_click(|_ev, window, _cx| {
                        window.remove_window();
                    })
                    .child("✕"),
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
                        .child(self.texts.t("escritorio.buscar_fondo")),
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

        let search_bar = div()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .h(px(m.search_height))
            .px(px(m.inner_pad * 0.85))
            .gap(px(m.row_gap * 1.2))
            .rounded(px(m.radius_control))
            .bg(t.search_bg)
            .border_1()
            .border_color(if self.editing_folder {
                t.slot_idle_border
            } else {
                t.search_border
            })
            .child(
                div()
                    .text_size(px(m.font_size_normal))
                    .text_color(t.subtext)
                    .child("⌕"),
            )
            .child(search_content)
            .child(
                div()
                    .text_size(px(m.font_size_small * 0.92))
                    .text_color(t.subtext)
                    .whitespace_nowrap()
                    .child(counter),
            );

        let mut list = div()
            .flex()
            .flex_col()
            .w_full()
            .h(px(m.list_height))
            .gap(px(m.row_gap));

        if total == 0 {
            let empty_text = if self.wallpapers.is_empty() {
                self.texts.t("escritorio.wp_vacio")
            } else {
                self.texts.t("escritorio.wp_sin_resultados")
            };
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size_full()
                    .rounded(px(m.radius_control))
                    .bg(t.slot_idle_bg)
                    .border_1()
                    .border_color(t.slot_idle_border)
                    .px(px(m.inner_pad))
                    .text_size(px(m.font_size_normal))
                    .text_color(t.subtext)
                    .text_center()
                    .child(empty_text),
            );
        } else {
            for pos in range {
                let Some(&idx) = self.filtered.get(pos) else {
                    continue;
                };
                let Some(item) = self.wallpapers.get(idx) else {
                    continue;
                };
                let is_selected = pos == selected;
                let is_applied = self
                    .current_applied
                    .as_ref()
                    .is_some_and(|cur| cur == &item.path);
                let click_path = item.path.clone();

                let thumb_path = self
                    .cache
                    .get(&item.path)
                    .filter(|c| c.thumb_ready)
                    .map(|c| c.thumb.clone());
                let thumb_el = match thumb_path {
                    Some(path) => img(path)
                        .w(px(m.thumb_width))
                        .h(px(m.thumb_height))
                        .rounded(px(m.radius_thumb))
                        .object_fit(ObjectFit::Cover)
                        .into_any_element(),
                    None => div()
                        .w(px(m.thumb_width))
                        .h(px(m.thumb_height))
                        .rounded(px(m.radius_thumb))
                        .bg(t.search_bg)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(m.font_size_small))
                        .text_color(t.subtext)
                        .child("⋯")
                        .into_any_element(),
                };

                let mut text_col = div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .justify_center()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(m.font_size_normal))
                            .font_weight(if is_selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(t.text)
                            .truncate()
                            .child(item.name.clone()),
                    );

                if is_applied {
                    text_col = text_col.child(
                        div().flex().flex_row().child(
                            div()
                                .px(px(m.card_pad))
                                .rounded(px(m.radius_thumb))
                                .bg(t.visual_badge_bg)
                                .text_size(px(m.font_size_small * 0.85))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.visual_badge_text)
                                .whitespace_nowrap()
                                .child(self.texts.t("escritorio.wp_activo")),
                        ),
                    );
                }

                let row = div()
                    .id(("wp-row", idx))
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .h(px(m.row_height))
                    .p(px(m.card_pad))
                    .gap(px(m.card_pad * 1.4))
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
                            view.ensure_selected_preview(cx);
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |view, _ev, _win, cx| {
                        view.apply_wallpaper(click_path.clone(), false, cx);
                    }))
                    .child(thumb_el)
                    .child(text_col);

                list = list.child(row);
            }
        }

        let left_col = div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(m.list_width))
            .h(px(m.body_height))
            .gap(px(m.section_gap))
            .child(search_bar)
            .child(list);

        let preview_panel = if let Some(selected_item) = self.selected_wallpaper().cloned() {
            let preview_src = self.cache.get(&selected_item.path).and_then(|c| {
                if c.preview_ready {
                    Some(c.preview.clone())
                } else if c.thumb_ready {
                    Some(c.thumb.clone())
                } else {
                    None
                }
            });
            let preview_h = (m.body_height
                - 2.0 * (m.card_pad + m.control_border)
                - m.search_height
                - m.card_pad * 1.2)
                .max(120.0);
            let is_applied = self
                .current_applied
                .as_ref()
                .is_some_and(|cur| cur == &selected_item.path);
            let apply_path = selected_item.path.clone();

            let preview_media = match preview_src {
                Some(path) => img(path)
                    .w_full()
                    .h_full()
                    .rounded(px(m.radius_thumb))
                    .object_fit(ObjectFit::Cover)
                    .into_any_element(),
                None => div()
                    .size_full()
                    .rounded(px(m.radius_thumb))
                    .bg(t.search_bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(m.font_size_normal))
                    .text_color(t.subtext)
                    .child(self.texts.t("escritorio.wp_cargando_preview"))
                    .into_any_element(),
            };

            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .h(px(m.body_height))
                .p(px(m.card_pad))
                .gap(px(m.card_pad * 1.2))
                .rounded(px(m.radius_control))
                .bg(t.slot_idle_bg)
                .border_1()
                .border_color(t.slot_idle_border)
                .child(
                    div()
                        .w_full()
                        .h(px(preview_h))
                        .overflow_hidden()
                        .rounded(px(m.radius_thumb))
                        .child(preview_media),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .w_full()
                        .h(px(m.search_height))
                        .gap(px(m.row_gap * 1.5))
                        .px(px(m.card_pad * 0.8))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(m.font_size_normal))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text)
                                .truncate()
                                .child(selected_item.name),
                        )
                        .child(
                            div()
                                .id("wp-apply-btn")
                                .h_full()
                                .px(px(m.inner_pad))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(m.radius_thumb))
                                .border_1()
                                .bg(if is_applied {
                                    t.visual_badge_bg
                                } else {
                                    t.slot_active_bg
                                })
                                .border_color(if is_applied {
                                    t.visual_badge_text
                                } else {
                                    t.slot_active_border
                                })
                                .text_size(px(m.font_size_small))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if is_applied {
                                    t.visual_badge_text
                                } else {
                                    t.text
                                })
                                .whitespace_nowrap()
                                .hover(move |s| {
                                    s.bg(t.slot_hover_bg).border_color(t.slot_hover_border)
                                })
                                .on_click(cx.listener(move |view, _ev, _win, cx| {
                                    view.apply_wallpaper(apply_path.clone(), false, cx);
                                }))
                                .child(if is_applied {
                                    self.texts.t("escritorio.wp_activo")
                                } else {
                                    self.texts.t("escritorio.wp_aplicar")
                                }),
                        ),
                )
        } else {
            div()
                .flex()
                .items_center()
                .justify_center()
                .flex_1()
                .min_w_0()
                .h(px(m.body_height))
                .rounded(px(m.radius_control))
                .bg(t.slot_idle_bg)
                .border_1()
                .border_color(t.slot_idle_border)
                .text_size(px(m.font_size_normal))
                .text_color(t.subtext)
                .child(self.texts.t("escritorio.wp_vacio"))
        };

        let body = div()
            .flex()
            .flex_row()
            .w_full()
            .h(px(m.body_height))
            .gap(px(m.section_gap))
            .child(left_col)
            .child(preview_panel);

        let random_on = self.config.random_enabled;
        let toggle_btn = div()
            .id("wp-random-toggle")
            .h(px(m.controls_height - 2.0 * m.card_pad))
            .px(px(m.inner_pad * 0.85))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(m.radius_thumb))
            .border_1()
            .bg(if random_on {
                t.visual_badge_bg
            } else {
                t.search_bg
            })
            .border_color(if random_on {
                t.visual_badge_text
            } else {
                t.slot_idle_border
            })
            .text_size(px(m.font_size_small))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if random_on {
                t.visual_badge_text
            } else {
                t.subtext
            })
            .whitespace_nowrap()
            .hover(move |s| s.bg(t.slot_hover_bg).border_color(t.slot_hover_border))
            .on_click(cx.listener(|view, _ev, _win, cx| {
                view.toggle_random_mode(cx);
            }))
            .child(if random_on {
                self.texts.t("escritorio.wp_modo_on")
            } else {
                self.texts.t("escritorio.wp_modo_off")
            });

        let mut presets_row = div().flex().flex_row().items_center().gap(px(m.row_gap));

        for &mins in INTERVAL_PRESETS {
            let active = self.config.interval_minutes == mins;
            let label = self
                .texts
                .t_fill("escritorio.wp_minutos", &[("n", &mins.to_string())]);
            presets_row = presets_row.child(
                div()
                    .id(("wp-preset", mins))
                    .h(px(m.controls_height - 2.0 * m.card_pad))
                    .px(px(m.card_pad * 1.4))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(m.radius_thumb))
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
                        FontWeight::MEDIUM
                    })
                    .text_color(if active { t.text } else { t.subtext })
                    .whitespace_nowrap()
                    .hover(move |s| s.bg(t.slot_hover_bg).border_color(t.slot_hover_border))
                    .on_click(cx.listener(move |view, _ev, _win, cx| {
                        view.set_interval(mins, cx);
                    }))
                    .child(label),
            );
        }

        let current_interval_label = self.texts.t_fill(
            "escritorio.wp_minutos",
            &[("n", &self.config.interval_minutes.to_string())],
        );

        let stepper = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(m.row_gap))
            .child(
                div()
                    .id("wp-int-dec")
                    .w(px(m.controls_height - 2.0 * m.card_pad))
                    .h(px(m.controls_height - 2.0 * m.card_pad))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(m.radius_thumb))
                    .border_1()
                    .bg(t.search_bg)
                    .border_color(t.slot_idle_border)
                    .text_size(px(m.font_size_normal))
                    .text_color(t.text)
                    .hover(move |s| s.bg(t.slot_hover_bg).border_color(t.slot_hover_border))
                    .on_click(cx.listener(|view, _ev, _win, cx| {
                        view.adjust_interval(false, cx);
                    }))
                    .child("−"),
            )
            .child(
                div()
                    .text_size(px(m.font_size_small))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.ram_text)
                    .whitespace_nowrap()
                    .child(current_interval_label),
            )
            .child(
                div()
                    .id("wp-int-inc")
                    .w(px(m.controls_height - 2.0 * m.card_pad))
                    .h(px(m.controls_height - 2.0 * m.card_pad))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(m.radius_thumb))
                    .border_1()
                    .bg(t.search_bg)
                    .border_color(t.slot_idle_border)
                    .text_size(px(m.font_size_normal))
                    .text_color(t.text)
                    .hover(move |s| s.bg(t.slot_hover_bg).border_color(t.slot_hover_border))
                    .on_click(cx.listener(|view, _ev, _win, cx| {
                        view.adjust_interval(true, cx);
                    }))
                    .child("+"),
            );

        let controls_bar = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(m.controls_height))
            .px(px(m.card_pad * 1.4))
            .gap(px(m.row_gap * 1.5))
            .rounded(px(m.radius_control))
            .bg(t.slot_idle_bg)
            .border_1()
            .border_color(t.slot_idle_border)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(m.row_gap * 1.4))
                    .child(
                        div()
                            .text_size(px(m.font_size_small))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(t.text)
                            .whitespace_nowrap()
                            .child(self.texts.t("escritorio.wp_modo_aleatorio")),
                    )
                    .child(toggle_btn),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(m.row_gap * 1.4))
                    .child(
                        div()
                            .text_size(px(m.font_size_small))
                            .text_color(t.subtext)
                            .whitespace_nowrap()
                            .child(self.texts.t("escritorio.wp_cada")),
                    )
                    .child(presets_row)
                    .child(stepper),
            );

        let footer_left = if let Some((msg, ok, at)) = &self.status_msg
            && at.elapsed() <= Duration::from_secs(4)
        {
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
                .child(display_wallpaper_dir(&self.config))
        };

        let footer = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(m.footer_height))
            .px(px(m.card_pad))
            .gap(px(m.section_gap))
            .child(footer_left)
            .child(
                div()
                    .text_size(px(m.font_size_small * 0.9))
                    .text_color(t.subtext)
                    .whitespace_nowrap()
                    .child(self.texts.t("escritorio.wp_ayuda")),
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
            .child(body)
            .child(controls_bar)
            .child(footer);

        // Marco exterior concéntrico centrado en la pantalla enfocada.
        div()
            .id("md-wallpaper-root")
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_pair_generates_valid_jpegs_and_skips_reprocessing()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("md-wp-cache-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;

        let src = dir.join("sample.png");
        let thumb = dir.join("sm-test.jpg");
        let preview = dir.join("lg-test.jpg");

        let img = image::RgbImage::from_fn(1200, 800, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8])
        });
        img.save(&src)?;

        assert!(generate_cached_pair(&src, &thumb, &preview));
        assert!(thumb.is_file());
        assert!(preview.is_file());

        let decoded_preview = image::open(&preview)?;
        assert!(decoded_preview.width() <= PREVIEW_MAX_W);
        assert!(decoded_preview.height() <= PREVIEW_MAX_H);

        let decoded_thumb = image::open(&thumb)?;
        assert!(decoded_thumb.width() <= THUMB_MAX_W);
        assert!(decoded_thumb.height() <= THUMB_MAX_H);

        // Segunda llamada: acierto de caché, sin reprocesar ni reescribir.
        assert!(!generate_cached_pair(&src, &thumb, &preview));

        let _ = fs::remove_dir_all(&dir);
        Ok(())
    }
}
