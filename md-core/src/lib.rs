//! Núcleo puro de MinimalistDots: paleta, idioma y búsqueda difusa.
//!
//! Sin `unsafe`, sin E/S salvo lectura de archivos de datos, y sin `panic`:
//! todo lo fallable devuelve `Result` o `Option`.

mod ai;
mod clip;
mod clock;
mod color;
mod desktop;
mod digest;
mod dmenu;
mod emoji;
mod fuzzy;
mod keybinds;
mod language;
mod launcher;
mod menu;
mod notify;
mod palette;
mod pomodoro;
mod process;
mod updates;
mod viewport;
mod volume;
mod wallpaper;

pub use ai::{
    AiCatalogItem, AiCategoryFilter, AiPanelMetrics, CAT_CODE, CAT_FIM, CAT_GEN, CAT_LIGHT,
    CAT_LOCAL, CAT_THINK, CATEGORIES, GIB, ModelsEnv, Preset, agent_tag, classify_agent_capability,
    dl_file, dl_repo, expand_env_vars, filter_ai_catalog, friendly_name, gib, parse_models_env,
    parse_preset, preset_bytes, preset_note_key, presets, ram_warn,
};
pub use clip::{
    ClipEntry, ClipFilter, ClipItem, ClipKind, classify_clip_entry, filter_clip_items,
    parse_clip_line, parse_clip_list,
};
pub use clock::ClockMetrics;
pub use color::{Color, ColorError};
pub use desktop::{DesktopEntry, IconIndex, data_dirs, discover_desktop_entries, exec_args};
pub use digest::{TreeDigestError, compute_tree_digest};
pub use dmenu::parse_dmenu_line;
pub use emoji::{EmojiItem, EmojiMetrics, filter_emojis};
pub use fuzzy::{fuzzy, score};
pub use keybinds::{
    BindsMetrics, Keybind, filter_keybinds, format_combo, keybind_categories, parse_keybinds,
    to_menu_entries,
};
pub use language::{
    Catalog, CatalogError, CatalogReport, LanguageMetrics, Translator, available_languages,
    base_of, fill, load_chain, read_settings_language, validate_language_catalogs,
};
pub use launcher::{
    LauncherItem, LauncherMetrics, build_launcher_items, rank_launcher_items, visible_icon_range,
};
pub use menu::{MenuEntry, MenuMode, filter};
pub use notify::{
    Action, Notification, NotifyFilter, NotifyMetrics, PopupMetrics, PopupNotification, Urgency,
    filter_notifications, format_menu_line, format_timestamp, parse_actions, parse_utc_offset,
};
pub use palette::{Palette, PaletteError};
pub use pomodoro::{Phase, Pomodoro, PomodoroError, PomodoroMetrics, TickEvent};
pub use process::{
    ProcStat, ProcessEntry, ProcessMetrics, RawProcSample, TaskFilter, TaskItem, TaskKind,
    TaskSort, VisualWindow, build_task_list, clean_cmdline, filter_and_sort_tasks, format_cpu,
    format_memory, parse_hypr_clients, parse_proc_stat, parse_ps, visible_row_range,
};
pub use updates::{Update, WelcomeMetrics, load_updates};
pub use viewport::ListViewport;
pub use volume::{
    AudioDevice, OsdMetrics, VolumeState, parse_wpctl_devices, slider_percent_from_x,
};
pub use wallpaper::{
    INTERVAL_PRESETS, MAX_INTERVAL_MINUTES, MIN_INTERVAL_MINUTES, Wallpaper, WallpaperConfig,
    WallpaperMetrics, discover_wallpapers, filter_wallpapers, pick_random_wallpaper,
};

#[cfg(test)]
mod test_util {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    /// Directorio temporal único por prueba; se borra al soltarlo.
    pub struct TempDir(PathBuf);

    impl TempDir {
        pub fn new(name: &str) -> std::io::Result<Self> {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir =
                std::env::temp_dir().join(format!("md_core_{name}_{}_{n}", std::process::id()));
            std::fs::create_dir_all(&dir)?;
            Ok(Self(dir))
        }

        pub fn path(&self) -> &Path {
            &self.0
        }

        pub fn write(&self, name: &str, contents: &str) -> std::io::Result<()> {
            std::fs::write(self.0.join(name), contents)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}
