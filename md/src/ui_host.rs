//! Servicio residente unificado en GPUI para las interfaces nativas de `md`.
//!
//! Mantiene un único proceso y contexto Wayland/GPU para:
//! - `launcher` (`Super + A`) — superior centrado
//! - `process` (`Super + G`) — inferior sobre Ironbar
//! - `notify` (`Super + N`) — lateral derecho
//! - `clip` (`Super + V`) — inferior sobre Ironbar
//! - `ai` (`Super + Alt + Shift + L`) — lateral izquierdo
//!
//! Controlado mediante `$XDG_RUNTIME_DIR/md-ui.sock`.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use gpui::{App, AsyncApp, DisplayId, QuitMode, WindowHandle};
use md_core::{IconIndex, LauncherItem, build_launcher_items, discover_desktop_entries};

use crate::ai_view::{self, AiView};
use crate::clip::{self, ClipView};
use crate::gpui_theme::GpuiTheme;
use crate::i18n::Texts;
use crate::launcher::{self, LauncherView};
use crate::notify::{self, NotifyHistoryView};
use crate::process::{self, ProcessView};
use crate::util;

/// Paneles nativos gestionados por el servicio unificado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Panel {
    Launcher,
    Process,
    Notify,
    Clip,
    Ai,
}

impl Panel {
    fn from_name(name: &str) -> Option<Self> {
        match name {
            "launcher" => Some(Self::Launcher),
            "process" => Some(Self::Process),
            "notify" => Some(Self::Notify),
            "clip" => Some(Self::Clip),
            "ai" => Some(Self::Ai),
            _ => None,
        }
    }
}

/// Órdenes soportadas por el socket `$XDG_RUNTIME_DIR/md-ui.sock`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DaemonCmd {
    Toggle(Panel),
    Open(Panel),
    Close(Panel),
    CloseAll,
    Quit,
}

/// Ventana activa gestionada por el servicio unificado.
enum ActiveWindow {
    Launcher(WindowHandle<LauncherView>),
    Process(WindowHandle<ProcessView>),
    Notify(WindowHandle<NotifyHistoryView>),
    Clip(WindowHandle<ClipView>),
    Ai(WindowHandle<AiView>),
}

impl ActiveWindow {
    fn panel(&self) -> Panel {
        match self {
            Self::Launcher(_) => Panel::Launcher,
            Self::Process(_) => Panel::Process,
            Self::Notify(_) => Panel::Notify,
            Self::Clip(_) => Panel::Clip,
            Self::Ai(_) => Panel::Ai,
        }
    }
}

/// Recursos compartidos precargados y recargados solo si cambian en disco.
pub(crate) struct HostState {
    pub(crate) launcher_items: Arc<Vec<LauncherItem>>,
    pub(crate) icons: Arc<IconIndex>,
    pub(crate) theme: GpuiTheme,
    palette_mtime: Option<SystemTime>,
    pub(crate) texts: Texts,
    pub(crate) launcher_prompt: gpui::SharedString,
    settings_mtime: Option<SystemTime>,
    lang_dir_mtime: Option<SystemTime>,
}

impl HostState {
    fn load() -> Self {
        let apps = discover_desktop_entries();
        let icons = Arc::new(IconIndex::discover());
        let launcher_items = Arc::new(build_launcher_items(&apps, &icons));
        let palette_mtime = util::palette_mtime();
        let theme = GpuiTheme::from_palette(&util::load_palette());
        let settings_mtime = file_mtime(&crate::i18n::settings_path());
        let lang_dir_mtime = file_mtime(&crate::i18n::lang_dir());
        let texts = Texts::load();
        let launcher_prompt = gpui::SharedString::from(texts.t("escritorio.buscar_app"));

        Self {
            launcher_items,
            icons,
            theme,
            palette_mtime,
            texts,
            launcher_prompt,
            settings_mtime,
            lang_dir_mtime,
        }
    }

    pub(crate) fn refresh_if_changed(&mut self) {
        let current_palette_mtime = util::palette_mtime();
        if current_palette_mtime != self.palette_mtime {
            self.theme = GpuiTheme::from_palette(&util::load_palette());
            self.palette_mtime = current_palette_mtime;
        }

        let current_settings_mtime = file_mtime(&crate::i18n::settings_path());
        let current_lang_dir_mtime = file_mtime(&crate::i18n::lang_dir());
        if current_settings_mtime != self.settings_mtime
            || current_lang_dir_mtime != self.lang_dir_mtime
        {
            self.texts = Texts::load();
            self.launcher_prompt = gpui::SharedString::from(self.texts.t("escritorio.buscar_app"));
            self.settings_mtime = current_settings_mtime;
            self.lang_dir_mtime = current_lang_dir_mtime;
        }
    }
}

/// Geometría lógica `(x, y, width, height)` del monitor enfocado según Hyprland.
#[derive(Debug, Clone, Copy)]
pub(crate) struct MonitorGeometry {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
}

/// Envía una orden al demonio unificado o lo arranca en segundo plano si no responde.
pub fn trigger_or_spawn(
    panel_cmd: &str,
    initial_panel: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let sock = socket_path();
    if is_current_daemon(&sock) && send_command(&sock, panel_cmd).is_ok() {
        return Ok(());
    }
    if send_command(&sock, "ping").is_ok() {
        stop_stale_daemon(&sock);
    }

    let exe = std::env::current_exe()?;
    Command::new(exe)
        .args(["launcher", "--daemon", "--panel", initial_panel])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}

/// Ejecuta el bucle residente único de GPUI.
pub fn run_daemon(initial_panel: Option<&str>) -> Result<(), Box<dyn std::error::Error>> {
    let sock = socket_path();
    if is_current_daemon(&sock) {
        if let Some(panel) = initial_panel {
            let cmd = match Panel::from_name(panel) {
                Some(Panel::Process) => "process:open",
                Some(Panel::Notify) => "notify:open",
                Some(Panel::Clip) => "clip:open",
                Some(Panel::Ai) => "ai:open",
                _ => "launcher:open",
            };
            let _ = send_command(&sock, cmd);
        }
        return Ok(());
    }
    if send_command(&sock, "ping").is_ok() {
        stop_stale_daemon(&sock);
    }

    // Cierra limpiamente el socket legado del antiguo demonio solo-launcher.
    let legacy_sock = legacy_launcher_socket_path();
    if legacy_sock.exists() {
        let _ = send_command(&legacy_sock, "quit");
        let _ = fs::remove_file(&legacy_sock);
    }

    if let Some(parent) = sock.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::remove_file(&sock);

    let exe_fp = current_exe_fingerprint().unwrap_or_default();
    let listener = UnixListener::bind(&sock)?;
    let sock_id = file_inode_id(&sock);
    let (tx, rx) = async_channel::bounded::<DaemonCmd>(32);

    let sock_for_thread = sock.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                continue;
            };
            let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
            let mut line = String::new();
            let mut reader = BufReader::new(&stream);
            if reader.read_line(&mut line).is_err() {
                continue;
            }
            let cmd = line.trim();
            if cmd == "ping" {
                let _ = stream.write_all(b"pong\n");
                let _ = stream.flush();
                continue;
            }
            if cmd == "exe" {
                let _ = stream.write_all(format!("{exe_fp}\n").as_bytes());
                let _ = stream.flush();
                continue;
            }
            if cmd == "quit" {
                let _ = tx.try_send(DaemonCmd::Quit);
                let _ = stream.write_all(b"ok\n");
                let _ = stream.flush();
                break;
            }
            let parsed = parse_daemon_cmd(cmd);
            let response = if let Some(daemon_cmd) = parsed {
                let _ = tx.try_send(daemon_cmd);
                "ok\n"
            } else {
                "err\n"
            };
            let _ = stream.write_all(response.as_bytes());
            let _ = stream.flush();
        }
        remove_socket_if_owned(&sock_for_thread, sock_id);
    });

    let initial_panel_parsed = initial_panel.and_then(Panel::from_name);
    let initial_state = HostState::load();

    gpui_platform::application()
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            let mut state = initial_state;
            let rx = rx.clone();

            cx.spawn(async move |cx: &mut AsyncApp| {
                let mut active: Option<ActiveWindow> = None;

                if let Some(panel) = initial_panel_parsed {
                    open_panel(panel, cx, &mut state, &mut active).await;
                }

                while let Ok(cmd) = rx.recv().await {
                    match cmd {
                        DaemonCmd::Toggle(panel) => {
                            if is_panel_open(cx, &active, panel) {
                                close_active(cx, &mut active);
                            } else {
                                open_panel(panel, cx, &mut state, &mut active).await;
                            }
                        }
                        DaemonCmd::Open(panel) => {
                            if !is_panel_open(cx, &active, panel) {
                                open_panel(panel, cx, &mut state, &mut active).await;
                            }
                        }
                        DaemonCmd::Close(panel) => {
                            if is_panel_open(cx, &active, panel) {
                                close_active(cx, &mut active);
                            }
                        }
                        DaemonCmd::CloseAll => {
                            close_active(cx, &mut active);
                        }
                        DaemonCmd::Quit => {
                            close_active(cx, &mut active);
                            cx.update(|cx| cx.quit());
                            break;
                        }
                    }
                }
            })
            .detach();
        });

    remove_socket_if_owned(&sock, sock_id);
    Ok(())
}

fn parse_daemon_cmd(cmd: &str) -> Option<DaemonCmd> {
    match cmd {
        "toggle" => return Some(DaemonCmd::Toggle(Panel::Launcher)),
        "open" => return Some(DaemonCmd::Open(Panel::Launcher)),
        "close" => return Some(DaemonCmd::CloseAll),
        _ => {}
    }
    let (panel_str, action) = cmd.split_once(':')?;
    let panel = Panel::from_name(panel_str)?;
    match action {
        "toggle" => Some(DaemonCmd::Toggle(panel)),
        "open" => Some(DaemonCmd::Open(panel)),
        "close" => Some(DaemonCmd::Close(panel)),
        _ => None,
    }
}

async fn open_panel(
    panel: Panel,
    cx: &mut AsyncApp,
    state: &mut HostState,
    active: &mut Option<ActiveWindow>,
) {
    close_active(cx, active);
    state.refresh_if_changed();
    *active = match panel {
        Panel::Launcher => launcher::open_window(cx, state)
            .await
            .map(ActiveWindow::Launcher),
        Panel::Process => process::open_window(cx, state)
            .await
            .map(ActiveWindow::Process),
        Panel::Notify => notify::open_window(cx, state)
            .await
            .map(ActiveWindow::Notify),
        Panel::Clip => clip::open_window(cx, state).await.map(ActiveWindow::Clip),
        Panel::Ai => ai_view::open_window(cx, state).await.map(ActiveWindow::Ai),
    };
}

fn is_handle_open<V: 'static>(cx: &mut AsyncApp, handle: WindowHandle<V>) -> bool {
    let target: gpui::AnyWindowHandle = handle.into();
    cx.update(|cx| cx.windows().contains(&target))
}

fn is_panel_open(cx: &mut AsyncApp, active: &Option<ActiveWindow>, panel: Panel) -> bool {
    let Some(current) = active.as_ref() else {
        return false;
    };
    if current.panel() != panel {
        return false;
    }
    match current {
        ActiveWindow::Launcher(h) => is_handle_open(cx, *h),
        ActiveWindow::Process(h) => is_handle_open(cx, *h),
        ActiveWindow::Notify(h) => is_handle_open(cx, *h),
        ActiveWindow::Clip(h) => is_handle_open(cx, *h),
        ActiveWindow::Ai(h) => is_handle_open(cx, *h),
    }
}

fn close_active(cx: &mut AsyncApp, active: &mut Option<ActiveWindow>) {
    let Some(current) = active.take() else {
        return;
    };
    match current {
        ActiveWindow::Launcher(h) => {
            let _ = h.update(cx, |_, window, _| window.remove_window());
        }
        ActiveWindow::Process(h) => {
            let _ = h.update(cx, |_, window, _| window.remove_window());
        }
        ActiveWindow::Notify(h) => {
            let _ = h.update(cx, |_, window, _| window.remove_window());
        }
        ActiveWindow::Clip(h) => {
            let _ = h.update(cx, |_, window, _| window.remove_window());
        }
        ActiveWindow::Ai(h) => {
            let _ = h.update(cx, |_, window, _| window.remove_window());
        }
    }
}

/// Realiza una consulta directa al socket IPC de Hyprland sin crear subprocesos.
pub(crate) fn hypr_ipc_request(command: &[u8]) -> Option<String> {
    let sig = std::env::var("HYPRLAND_INSTANCE_SIGNATURE").ok()?;
    let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_owned());
    let path = PathBuf::from(runtime)
        .join("hypr")
        .join(sig)
        .join(".socket.sock");

    let mut stream = UnixStream::connect(path).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(100)));
    stream.write_all(command).ok()?;

    let mut raw = String::new();
    stream.read_to_string(&mut raw).ok()?;
    Some(raw)
}

/// Consulta `j/monitors` para conocer la resolución lógica del monitor enfocado.
pub(crate) fn focused_monitor_geometry() -> Option<MonitorGeometry> {
    let raw = hypr_ipc_request(b"j/monitors")?;
    let monitors: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let list = monitors.as_array()?;

    let target = list
        .iter()
        .find(|m| m.get("focused").and_then(|v| v.as_bool()) == Some(true))
        .or_else(|| list.first())?;

    let scale = target
        .get("scale")
        .and_then(|v| v.as_f64())
        .filter(|&s| s > 0.0)
        .unwrap_or(1.0) as f32;
    let raw_w = target.get("width").and_then(|v| v.as_f64())? as f32;
    let raw_h = target.get("height").and_then(|v| v.as_f64())? as f32;
    let transform = target
        .get("transform")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let x = target.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
    let y = target.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;

    let (w, h) = if matches!(transform, 1 | 3 | 5 | 7) {
        (raw_h / scale, raw_w / scale)
    } else {
        (raw_w / scale, raw_h / scale)
    };

    Some(MonitorGeometry {
        x,
        y,
        width: w.max(360.0),
        height: h.max(360.0),
    })
}

/// Empareja la geometría lógica de Hyprland con un `DisplayId` de GPUI/Wayland.
pub(crate) fn resolve_target_display(
    cx: &App,
    monitor: Option<MonitorGeometry>,
) -> (Option<DisplayId>, f32, f32) {
    let displays = cx.displays();
    if let Some(m) = monitor {
        let matched = displays.iter().find(|d| {
            let b = d.bounds();
            let dx = (f32::from(b.origin.x) - m.x).abs();
            let dy = (f32::from(b.origin.y) - m.y).abs();
            let dw = (f32::from(b.size.width) - m.width).abs();
            let dh = (f32::from(b.size.height) - m.height).abs();
            dx <= 2.0 && dy <= 2.0 && dw <= 4.0 && dh <= 4.0
        });
        let display_id = matched.or_else(|| displays.first()).map(|d| d.id());
        return (display_id, m.width, m.height);
    }

    if let Some(first) = displays.first() {
        let b = first.bounds();
        return (
            Some(first.id()),
            f32::from(b.size.width).max(360.0),
            f32::from(b.size.height).max(360.0),
        );
    }

    (None, 1920.0, 1080.0)
}

fn socket_path() -> PathBuf {
    if let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR")
        && !runtime.is_empty()
    {
        return PathBuf::from(runtime).join("md-ui.sock");
    }
    let user = std::env::var("USER").unwrap_or_else(|_| "user".to_owned());
    PathBuf::from(format!("/tmp/md-ui-{user}.sock"))
}

fn legacy_launcher_socket_path() -> PathBuf {
    if let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR")
        && !runtime.is_empty()
    {
        return PathBuf::from(runtime).join("md-launcher.sock");
    }
    let user = std::env::var("USER").unwrap_or_else(|_| "user".to_owned());
    PathBuf::from(format!("/tmp/md-launcher-{user}.sock"))
}

fn send_command(sock: &Path, cmd: &str) -> Result<String, std::io::Error> {
    let mut stream = UnixStream::connect(sock)?;
    stream.set_read_timeout(Some(Duration::from_millis(300)))?;
    stream.set_write_timeout(Some(Duration::from_millis(300)))?;
    stream.write_all(cmd.as_bytes())?;
    stream.write_all(b"\n")?;
    stream.flush()?;

    let mut reply = String::new();
    let mut reader = BufReader::new(&stream);
    reader.read_line(&mut reply)?;
    Ok(reply.trim().to_owned())
}

fn file_inode_id(path: &Path) -> Option<(u64, u64)> {
    fs::metadata(path).ok().map(|meta| (meta.dev(), meta.ino()))
}

fn current_exe_fingerprint() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let (dev, ino) = file_inode_id(&exe)?;
    Some(format!("{dev}:{ino}"))
}

fn is_current_daemon(sock: &Path) -> bool {
    let Some(local) = current_exe_fingerprint() else {
        return false;
    };
    matches!(send_command(sock, "exe"), Ok(remote) if remote == local)
}

fn stop_stale_daemon(sock: &Path) {
    if send_command(sock, "quit").is_ok() {
        for _ in 0..40 {
            if !sock.exists() && send_command(sock, "ping").is_err() {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        // Espera breve para que un demonio antiguo termine `cx.quit()` y su borrado del socket.
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn remove_socket_if_owned(sock: &Path, expected_id: Option<(u64, u64)>) {
    if expected_id.is_some() && file_inode_id(sock) == expected_id {
        let _ = fs::remove_file(sock);
    }
}

fn file_mtime(path: &Path) -> Option<SystemTime> {
    fs::metadata(path)
        .ok()
        .and_then(|meta| meta.modified().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remove_socket_if_owned_only_deletes_matching_inode() -> Result<(), std::io::Error> {
        let pid = std::process::id();
        let sock = std::env::temp_dir().join(format!("md-ui-host-test-{pid}.sock"));
        let replacement = std::env::temp_dir().join(format!("md-ui-host-test-{pid}.new"));

        fs::write(&sock, b"old")?;
        let old_id = file_inode_id(&sock);

        fs::write(&replacement, b"new")?;
        fs::rename(&replacement, &sock)?;
        let new_id = file_inode_id(&sock);

        assert_ne!(old_id, new_id);

        remove_socket_if_owned(&sock, old_id);
        assert!(sock.exists());

        remove_socket_if_owned(&sock, new_id);
        assert!(!sock.exists());
        Ok(())
    }

    #[test]
    fn parse_daemon_cmd_handles_all_panels() {
        assert_eq!(
            parse_daemon_cmd("notify:toggle"),
            Some(DaemonCmd::Toggle(Panel::Notify))
        );
        assert_eq!(
            parse_daemon_cmd("ai:open"),
            Some(DaemonCmd::Open(Panel::Ai))
        );
        assert_eq!(
            parse_daemon_cmd("process:close"),
            Some(DaemonCmd::Close(Panel::Process))
        );
        assert_eq!(
            parse_daemon_cmd("toggle"),
            Some(DaemonCmd::Toggle(Panel::Launcher))
        );
        assert_eq!(parse_daemon_cmd("unknown:toggle"), None);
    }
}
