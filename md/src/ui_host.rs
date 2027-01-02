//! Servicio residente unificado en GPUI para las interfaces nativas de `md`.
//!
//! Mantiene un único proceso y contexto Wayland/GPU (`LayerShell`) para:
//! - Paneles activos (uno a la vez): `launcher`, `process`, `notify`, `clip`,
//!   `ai`, `aicode`, `wallpaper`, `binds`, `language`, `menu`, `welcome`,
//!   `emoji` y `volume`.
//! - Ranuras persistentes independientes: `osd` (píldora de audio/micrófono),
//!   `popups` (toasts de notificaciones en vivo), `clock` (reloj `Layer::Bottom`),
//!   `pomodoro` (compacto sobre Ironbar o descanso centrado) y el temporizador
//!   de rotación aleatoria de fondos.
//!
//! Controlado mediante `$XDG_RUNTIME_DIR/md-ui.sock`.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use gpui::{App, AsyncApp, DisplayId, QuitMode, WindowHandle};
use md_core::{
    IconIndex, LauncherItem, Pomodoro, TickEvent, build_launcher_items, discover_desktop_entries,
};

use crate::ai_code_view::{self, AiCodeView};
use crate::ai_view::{self, AiView};
use crate::binds::{self, BindsView};
use crate::clip::{self, ClipView};
use crate::clock::{self, ClockView};
use crate::emoji::{self, EmojiView};
use crate::gpui_theme::GpuiTheme;
use crate::i18n::Texts;
use crate::language::{self, LanguageView};
use crate::launcher::{self, LauncherView};
use crate::menu::{self, MenuView};
use crate::notify::{self, NotifyHistoryView, NotifyPopupsView};
use crate::pomodoro::{self, PomodoroView};
use crate::process::{self, ProcessView};
use crate::util;
use crate::volume::{self, AudioChannel, OsdView, VolumePanelView};
use crate::wallpaper::{self, WallpaperView};
use crate::welcome::{self, WelcomeView};

/// Paneles nativos gestionados por el servicio unificado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Panel {
    Launcher,
    Process,
    Notify,
    Clip,
    Ai,
    Wallpaper,
    Binds,
    Language,
    AiCode(&'static str),
    Menu,
    Welcome,
    Emoji,
    Volume,
}

impl Panel {
    fn from_name(name: &str) -> Option<Self> {
        match name {
            "launcher" => Some(Self::Launcher),
            "process" => Some(Self::Process),
            "notify" => Some(Self::Notify),
            "clip" => Some(Self::Clip),
            "ai" => Some(Self::Ai),
            "wallpaper" => Some(Self::Wallpaper),
            "binds" => Some(Self::Binds),
            "language" => Some(Self::Language),
            "aicode" | "aicode:antigravity" => Some(Self::AiCode("antigravity")),
            "aicode:ide" => Some(Self::AiCode("ide")),
            "welcome" => Some(Self::Welcome),
            "emoji" => Some(Self::Emoji),
            "volume" => Some(Self::Volume),
            _ => None,
        }
    }

    fn same_kind(self, other: Self) -> bool {
        matches!(
            (self, other),
            (Self::Launcher, Self::Launcher)
                | (Self::Process, Self::Process)
                | (Self::Notify, Self::Notify)
                | (Self::Clip, Self::Clip)
                | (Self::Ai, Self::Ai)
                | (Self::Wallpaper, Self::Wallpaper)
                | (Self::Binds, Self::Binds)
                | (Self::Language, Self::Language)
                | (Self::AiCode(_), Self::AiCode(_))
                | (Self::Menu, Self::Menu)
                | (Self::Welcome, Self::Welcome)
                | (Self::Emoji, Self::Emoji)
                | (Self::Volume, Self::Volume)
        )
    }
}

/// Órdenes soportadas por el socket `$XDG_RUNTIME_DIR/md-ui.sock`.
#[derive(Debug, Clone)]
enum DaemonCmd {
    Toggle(Panel),
    Open(Panel),
    Close(Panel),
    ShowOsd(AudioChannel),
    SyncPopups,
    ToggleClock,
    OpenClock,
    CloseClock,
    StartPomodoro {
        focus: u32,
        brk: u32,
        sessions: u32,
    },
    StopPomodoro,
    SyncPomodoro,
    PomodoroStatus(async_channel::Sender<String>),
    Menu {
        req_path: PathBuf,
        reply: async_channel::Sender<String>,
    },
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
    Wallpaper(WindowHandle<WallpaperView>),
    Binds(WindowHandle<BindsView>),
    Language(WindowHandle<LanguageView>),
    AiCode(WindowHandle<AiCodeView>),
    Menu(WindowHandle<MenuView>),
    Welcome(WindowHandle<WelcomeView>),
    Emoji(WindowHandle<EmojiView>),
    Volume(WindowHandle<VolumePanelView>),
}

impl ActiveWindow {
    fn panel(&self) -> Panel {
        match self {
            Self::Launcher(_) => Panel::Launcher,
            Self::Process(_) => Panel::Process,
            Self::Notify(_) => Panel::Notify,
            Self::Clip(_) => Panel::Clip,
            Self::Ai(_) => Panel::Ai,
            Self::Wallpaper(_) => Panel::Wallpaper,
            Self::Binds(_) => Panel::Binds,
            Self::Language(_) => Panel::Language,
            Self::AiCode(_) => Panel::AiCode("antigravity"),
            Self::Menu(_) => Panel::Menu,
            Self::Welcome(_) => Panel::Welcome,
            Self::Emoji(_) => Panel::Emoji,
            Self::Volume(_) => Panel::Volume,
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

/// Envía una orden al demonio solo si ya está activo (no lo arranca).
pub(crate) fn send_if_running(cmd: &str) {
    let sock = socket_path();
    if is_current_daemon(&sock) {
        let _ = send_command(&sock, cmd);
    }
}

/// Consulta una respuesta síncrona al demonio solo si ya está activo.
pub(crate) fn query_if_running(cmd: &str) -> Option<String> {
    let sock = socket_path();
    if is_current_daemon(&sock) {
        send_command(&sock, cmd).ok()
    } else {
        None
    }
}

/// Garantiza que el demonio residente GPUI actual esté vivo y devuelve la ruta del socket.
pub fn ensure_daemon_running() -> Result<PathBuf, Box<dyn std::error::Error>> {
    let sock = socket_path();
    if is_current_daemon(&sock) {
        return Ok(sock);
    }
    if send_command(&sock, "ping").is_ok() {
        stop_stale_daemon(&sock);
    }

    let exe = std::env::current_exe()?;
    Command::new(exe)
        .args(["launcher", "--daemon"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;

    for _ in 0..80 {
        if is_current_daemon(&sock) {
            return Ok(sock);
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    Err(std::io::Error::other("no se pudo conectar al demonio GPUI").into())
}

/// Envía una petición síncrona de menú genérico (`md menu`) al demonio residente.
pub fn request_menu(req_path: &Path) -> Result<String, Box<dyn std::error::Error>> {
    let sock = ensure_daemon_running()?;
    let mut stream = UnixStream::connect(&sock)?;
    stream.set_write_timeout(Some(Duration::from_millis(500)))?;
    stream.write_all(format!("menu:{}\n", req_path.display()).as_bytes())?;
    stream.flush()?;

    let mut reply = String::new();
    let mut reader = BufReader::new(&stream);
    reader.read_line(&mut reply)?;
    Ok(reply.trim().to_owned())
}

fn forward_initial_panel(sock: &Path, initial_panel: Option<&str>) {
    let Some(panel) = initial_panel else {
        return;
    };
    let cmd = if let Some(rest) = panel.strip_prefix("pomodoro:") {
        format!("pomodoro:start:{rest}")
    } else {
        match panel {
            "osd:sink" => "osd:sink".to_owned(),
            "osd:mic" => "osd:mic".to_owned(),
            "popups" => "popups:sync".to_owned(),
            "clock" => "clock:open".to_owned(),
            _ => match Panel::from_name(panel) {
                Some(Panel::Process) => "process:open".to_owned(),
                Some(Panel::Notify) => "notify:open".to_owned(),
                Some(Panel::Clip) => "clip:open".to_owned(),
                Some(Panel::Ai) => "ai:open".to_owned(),
                Some(Panel::Wallpaper) => "wallpaper:open".to_owned(),
                Some(Panel::Binds) => "binds:open".to_owned(),
                Some(Panel::Language) => "language:open".to_owned(),
                Some(Panel::AiCode("ide")) => "aicode:open:ide".to_owned(),
                Some(Panel::AiCode(_)) => "aicode:open:antigravity".to_owned(),
                Some(Panel::Welcome) => "welcome:open".to_owned(),
                Some(Panel::Emoji) => "emoji:open".to_owned(),
                Some(Panel::Volume) => "volume:open".to_owned(),
                _ => "launcher:open".to_owned(),
            },
        }
    };
    let _ = send_command(sock, &cmd);
}

/// Ejecuta el bucle residente único de GPUI.
pub fn run_daemon(initial_panel: Option<&str>) -> Result<(), Box<dyn std::error::Error>> {
    let sock = socket_path();
    if let Some(parent) = sock.parent() {
        let _ = fs::create_dir_all(parent);
    }

    let listener = match UnixListener::bind(&sock) {
        Ok(listener) => listener,
        Err(err) if err.kind() == std::io::ErrorKind::AddrInUse => {
            if is_current_daemon(&sock) {
                forward_initial_panel(&sock, initial_panel);
                return Ok(());
            }
            if send_command(&sock, "ping").is_ok() {
                stop_stale_daemon(&sock);
            }
            let _ = fs::remove_file(&sock);
            match UnixListener::bind(&sock) {
                Ok(listener) => listener,
                Err(retry_err)
                    if retry_err.kind() == std::io::ErrorKind::AddrInUse
                        && is_current_daemon(&sock) =>
                {
                    forward_initial_panel(&sock, initial_panel);
                    return Ok(());
                }
                Err(retry_err) => return Err(retry_err.into()),
            }
        }
        Err(err) => return Err(err.into()),
    };

    // Cierra limpiamente el socket legado del antiguo demonio solo-launcher.
    let legacy_sock = legacy_launcher_socket_path();
    if legacy_sock.exists() {
        let _ = send_command(&legacy_sock, "quit");
        let _ = fs::remove_file(&legacy_sock);
    }

    let exe_fp = current_exe_fingerprint().unwrap_or_default();
    let sock_id = file_inode_id(&sock);
    let (tx, rx) = async_channel::bounded::<DaemonCmd>(32);
    let tx_tick = tx.clone();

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
            if cmd == "pomodoro:status" {
                let (reply_tx, reply_rx) = async_channel::bounded::<String>(1);
                let reply = if tx.try_send(DaemonCmd::PomodoroStatus(reply_tx)).is_ok() {
                    reply_rx
                        .recv_blocking()
                        .unwrap_or_else(|_| "idle".to_owned())
                } else {
                    "idle".to_owned()
                };
                let _ = stream.write_all(format!("{reply}\n").as_bytes());
                let _ = stream.flush();
                continue;
            }
            if let Some(path_str) = cmd.strip_prefix("menu:") {
                let (reply_tx, reply_rx) = async_channel::bounded::<String>(1);
                let req_path = PathBuf::from(path_str.trim());
                if tx
                    .try_send(DaemonCmd::Menu {
                        req_path,
                        reply: reply_tx,
                    })
                    .is_ok()
                {
                    std::thread::spawn(move || {
                        let reply = reply_rx
                            .recv_blocking()
                            .unwrap_or_else(|_| r#"{"type":"cancelled"}"#.to_owned());
                        let _ = stream.write_all(format!("{reply}\n").as_bytes());
                        let _ = stream.flush();
                    });
                } else {
                    let _ = stream.write_all(b"{\"type\":\"cancelled\"}\n");
                    let _ = stream.flush();
                }
                continue;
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

    let initial_osd_channel = match initial_panel {
        Some("osd:sink") => Some(AudioChannel::Sink),
        Some("osd:mic") => Some(AudioChannel::Source),
        _ => None,
    };
    let initial_sync_popups = initial_panel == Some("popups");
    let initial_open_clock = initial_panel == Some("clock");
    let initial_pomodoro = initial_panel
        .and_then(|p| p.strip_prefix("pomodoro:"))
        .and_then(parse_pomodoro_triple);
    let initial_panel_parsed = initial_panel.and_then(Panel::from_name);
    let initial_state = HostState::load();

    gpui_platform::application()
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            let mut state = initial_state;
            let rx = rx.clone();

            cx.spawn(async move |cx: &mut AsyncApp| {
                spawn_wallpaper_scheduler(cx);
            })
            .detach();

            cx.spawn(async move |cx: &mut AsyncApp| {
                let mut active: Option<ActiveWindow> = None;
                let mut osd: Option<WindowHandle<OsdView>> = None;
                let mut popups: Option<WindowHandle<NotifyPopupsView>> = None;
                let mut clock: Option<WindowHandle<ClockView>> = None;
                let mut pomodoro_state: Option<Arc<Mutex<Pomodoro>>> = None;
                let mut pomodoro_win: Option<WindowHandle<PomodoroView>> = None;
                let mut pomodoro_big = false;
                let pomodoro_gen = Arc::new(std::sync::atomic::AtomicU64::new(0));

                if let Some(channel) = initial_osd_channel {
                    osd = volume::open_osd_window(cx, &state, channel).await;
                } else if initial_sync_popups {
                    sync_popups(cx, &mut state, &active, &mut popups).await;
                } else if initial_open_clock {
                    clock = clock::open_window(cx, &state).await;
                } else if let Some((focus, brk, sessions)) = initial_pomodoro {
                    start_pomodoro(
                        focus,
                        brk,
                        sessions,
                        cx,
                        &mut state,
                        &tx_tick,
                        &pomodoro_gen,
                        &mut pomodoro_state,
                        &mut pomodoro_win,
                        &mut pomodoro_big,
                    )
                    .await;
                } else if let Some(panel) = initial_panel_parsed {
                    open_panel(panel, cx, &mut state, &mut active, &mut osd, &mut popups).await;
                }

                while let Ok(cmd) = rx.recv().await {
                    match cmd {
                        DaemonCmd::Toggle(panel) => {
                            if is_panel_open(cx, &active, panel) {
                                close_active(cx, &mut active);
                            } else {
                                open_panel(
                                    panel,
                                    cx,
                                    &mut state,
                                    &mut active,
                                    &mut osd,
                                    &mut popups,
                                )
                                .await;
                            }
                        }
                        DaemonCmd::Open(panel) => {
                            if !is_panel_open(cx, &active, panel) {
                                open_panel(
                                    panel,
                                    cx,
                                    &mut state,
                                    &mut active,
                                    &mut osd,
                                    &mut popups,
                                )
                                .await;
                            }
                        }
                        DaemonCmd::Close(panel) => {
                            if is_panel_open(cx, &active, panel) {
                                close_active(cx, &mut active);
                            }
                        }
                        DaemonCmd::ShowOsd(channel) => {
                            if let Some(ActiveWindow::Volume(h)) = active.as_ref()
                                && is_handle_open(cx, *h)
                            {
                                let _ = h.update(cx, |view, _win, cx| {
                                    view.refresh_from_system(cx);
                                });
                            } else if let Some(h) = osd.as_ref()
                                && is_handle_open(cx, *h)
                            {
                                let _ = h.update(cx, |view, _win, cx| {
                                    view.refresh_from_system(channel, cx);
                                });
                            } else {
                                state.refresh_if_changed();
                                osd = volume::open_osd_window(cx, &state, channel).await;
                            }
                        }
                        DaemonCmd::SyncPopups => {
                            sync_popups(cx, &mut state, &active, &mut popups).await;
                        }
                        DaemonCmd::ToggleClock => {
                            if clock.as_ref().is_some_and(|h| is_handle_open(cx, *h)) {
                                close_clock(cx, &mut clock);
                            } else {
                                state.refresh_if_changed();
                                clock = clock::open_window(cx, &state).await;
                            }
                        }
                        DaemonCmd::OpenClock => {
                            if !clock.as_ref().is_some_and(|h| is_handle_open(cx, *h)) {
                                state.refresh_if_changed();
                                clock = clock::open_window(cx, &state).await;
                            }
                        }
                        DaemonCmd::CloseClock => {
                            close_clock(cx, &mut clock);
                        }
                        DaemonCmd::StartPomodoro {
                            focus,
                            brk,
                            sessions,
                        } => {
                            start_pomodoro(
                                focus,
                                brk,
                                sessions,
                                cx,
                                &mut state,
                                &tx_tick,
                                &pomodoro_gen,
                                &mut pomodoro_state,
                                &mut pomodoro_win,
                                &mut pomodoro_big,
                            )
                            .await;
                        }
                        DaemonCmd::StopPomodoro => {
                            pomodoro_gen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                            pomodoro_state = None;
                            close_pomodoro(cx, &mut pomodoro_win);
                        }
                        DaemonCmd::SyncPomodoro => {
                            if let Some(shared) = pomodoro_state.clone() {
                                let want_big =
                                    shared.lock().map(|p| p.is_big_break()).unwrap_or(false);
                                if want_big == pomodoro_big
                                    && let Some(h) = pomodoro_win.as_ref()
                                    && is_handle_open(cx, *h)
                                {
                                    let _ = h.update(cx, |view, _win, cx| {
                                        view.notify_refresh(cx);
                                    });
                                } else {
                                    close_pomodoro(cx, &mut pomodoro_win);
                                    state.refresh_if_changed();
                                    pomodoro_big = want_big;
                                    pomodoro_win =
                                        pomodoro::open_window(cx, &state, shared, want_big).await;
                                }
                            } else {
                                close_pomodoro(cx, &mut pomodoro_win);
                            }
                        }
                        DaemonCmd::PomodoroStatus(reply) => {
                            let status = if pomodoro_state.is_some() {
                                "running"
                            } else {
                                "idle"
                            };
                            let _ = reply.try_send(status.to_owned());
                        }
                        DaemonCmd::Menu { req_path, reply } => {
                            close_active(cx, &mut active);
                            state.refresh_if_changed();
                            active = menu::open_window(cx, &state, req_path, reply)
                                .await
                                .map(ActiveWindow::Menu);
                        }
                        DaemonCmd::CloseAll => {
                            close_active(cx, &mut active);
                            close_osd(cx, &mut osd);
                            close_popups(cx, &mut popups);
                        }
                        DaemonCmd::Quit => {
                            pomodoro_gen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                            close_active(cx, &mut active);
                            close_osd(cx, &mut osd);
                            close_popups(cx, &mut popups);
                            close_clock(cx, &mut clock);
                            close_pomodoro(cx, &mut pomodoro_win);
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
        "aicode:toggle:ide" => return Some(DaemonCmd::Toggle(Panel::AiCode("ide"))),
        "aicode:open:ide" => return Some(DaemonCmd::Open(Panel::AiCode("ide"))),
        "aicode:close:ide" => return Some(DaemonCmd::Close(Panel::AiCode("ide"))),
        "aicode:toggle:antigravity" => {
            return Some(DaemonCmd::Toggle(Panel::AiCode("antigravity")));
        }
        "aicode:open:antigravity" => return Some(DaemonCmd::Open(Panel::AiCode("antigravity"))),
        "aicode:close:antigravity" => return Some(DaemonCmd::Close(Panel::AiCode("antigravity"))),
        "osd:sink" => return Some(DaemonCmd::ShowOsd(AudioChannel::Sink)),
        "osd:mic" => return Some(DaemonCmd::ShowOsd(AudioChannel::Source)),
        "popups:sync" => return Some(DaemonCmd::SyncPopups),
        "clock:toggle" => return Some(DaemonCmd::ToggleClock),
        "clock:open" => return Some(DaemonCmd::OpenClock),
        "clock:close" => return Some(DaemonCmd::CloseClock),
        "pomodoro:stop" => return Some(DaemonCmd::StopPomodoro),
        "pomodoro:sync" => return Some(DaemonCmd::SyncPomodoro),
        _ => {}
    }
    if let Some(rest) = cmd.strip_prefix("pomodoro:start:") {
        let (focus, brk, sessions) = parse_pomodoro_triple(rest)?;
        return Some(DaemonCmd::StartPomodoro {
            focus,
            brk,
            sessions,
        });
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
    osd: &mut Option<WindowHandle<OsdView>>,
    popups: &mut Option<WindowHandle<NotifyPopupsView>>,
) {
    close_active(cx, active);
    if panel == Panel::Volume {
        close_osd(cx, osd);
    }
    if panel == Panel::Notify {
        close_popups(cx, popups);
    }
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
        Panel::Wallpaper => wallpaper::open_window(cx, state)
            .await
            .map(ActiveWindow::Wallpaper),
        Panel::Binds => binds::open_window(cx, state).await.map(ActiveWindow::Binds),
        Panel::Language => language::open_window(cx, state)
            .await
            .map(ActiveWindow::Language),
        Panel::AiCode(tool) => ai_code_view::open_window(cx, state, tool)
            .await
            .map(ActiveWindow::AiCode),
        Panel::Menu => None,
        Panel::Welcome => welcome::open_window(cx, state)
            .await
            .map(ActiveWindow::Welcome),
        Panel::Emoji => emoji::open_window(cx, state).await.map(ActiveWindow::Emoji),
        Panel::Volume => volume::open_panel_window(cx, state)
            .await
            .map(ActiveWindow::Volume),
    };
}

fn close_osd(cx: &mut AsyncApp, osd: &mut Option<WindowHandle<OsdView>>) {
    if let Some(h) = osd.take() {
        let _ = h.update(cx, |_, window, _| window.remove_window());
    }
}

fn close_popups(cx: &mut AsyncApp, popups: &mut Option<WindowHandle<NotifyPopupsView>>) {
    if let Some(h) = popups.take() {
        let _ = h.update(cx, |_, window, _| window.remove_window());
    }
}

fn close_clock(cx: &mut AsyncApp, clock: &mut Option<WindowHandle<ClockView>>) {
    if let Some(h) = clock.take() {
        let _ = h.update(cx, |_, window, _| window.remove_window());
    }
}

fn close_pomodoro(cx: &mut AsyncApp, win: &mut Option<WindowHandle<PomodoroView>>) {
    if let Some(h) = win.take() {
        let _ = h.update(cx, |_, window, _| window.remove_window());
    }
}

fn parse_pomodoro_triple(raw: &str) -> Option<(u32, u32, u32)> {
    let mut parts = raw.split(':');
    let focus: u32 = parts.next()?.parse().ok()?;
    let brk: u32 = parts.next()?.parse().ok()?;
    let sessions: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || focus == 0 || brk == 0 || sessions == 0 {
        return None;
    }
    Some((focus, brk, sessions))
}

#[allow(clippy::too_many_arguments)]
async fn start_pomodoro(
    focus: u32,
    brk: u32,
    sessions: u32,
    cx: &mut AsyncApp,
    state: &mut HostState,
    tx: &async_channel::Sender<DaemonCmd>,
    generation: &Arc<std::sync::atomic::AtomicU64>,
    pomodoro_state: &mut Option<Arc<Mutex<Pomodoro>>>,
    pomodoro_win: &mut Option<WindowHandle<PomodoroView>>,
    pomodoro_big: &mut bool,
) {
    let Ok(model) = Pomodoro::new(focus, brk, sessions) else {
        return;
    };
    let my_gen = generation.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    let shared = Arc::new(Mutex::new(model));
    *pomodoro_state = Some(shared.clone());
    close_pomodoro(cx, pomodoro_win);
    state.refresh_if_changed();
    *pomodoro_big = false;
    *pomodoro_win = pomodoro::open_window(cx, state, shared.clone(), false).await;

    let tx_loop = tx.clone();
    let gen_loop = generation.clone();
    let texts = state.texts.clone();
    cx.spawn(async move |cx: &mut AsyncApp| {
        loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            if gen_loop.load(std::sync::atomic::Ordering::SeqCst) != my_gen {
                break;
            }
            let event = {
                let Ok(mut p) = shared.lock() else {
                    break;
                };
                p.tick()
            };
            match event {
                TickEvent::Ticking => {
                    let _ = tx_loop.try_send(DaemonCmd::SyncPomodoro);
                }
                TickEvent::BreakStarted { .. } => {
                    pomodoro::spawn_sound_detached();
                    let body = texts.t("escritorio.pomodoro_descansar");
                    std::thread::spawn(move || {
                        util::notify_send("Pomodoro", 4000, &body, "");
                    });
                    let _ = tx_loop.try_send(DaemonCmd::SyncPomodoro);
                }
                TickEvent::FocusStarted { .. } => {
                    pomodoro::spawn_sound_detached();
                    let body = texts.t("escritorio.pomodoro_a_concentrarse");
                    std::thread::spawn(move || {
                        util::notify_send("Pomodoro", 4000, &body, "");
                    });
                    let _ = tx_loop.try_send(DaemonCmd::SyncPomodoro);
                }
                TickEvent::Finished { .. } => {
                    pomodoro::spawn_sound_detached();
                    let body = texts.t("escritorio.pomodoro_completado");
                    std::thread::spawn(move || {
                        util::notify_send("Pomodoro", 4000, &body, "");
                    });
                    let _ = tx_loop.try_send(DaemonCmd::StopPomodoro);
                    break;
                }
            }
        }
    })
    .detach();
}

async fn sync_popups(
    cx: &mut AsyncApp,
    state: &mut HostState,
    active: &Option<ActiveWindow>,
    popups: &mut Option<WindowHandle<NotifyPopupsView>>,
) {
    let items = crate::notifd::read_active_popups();
    if items.is_empty() || is_panel_open(cx, active, Panel::Notify) {
        close_popups(cx, popups);
        return;
    }
    state.refresh_if_changed();
    let theme = state.theme;
    if let Some(h) = popups.as_ref()
        && is_handle_open(cx, *h)
    {
        let _ = h.update(cx, |view, window, cx| {
            view.sync_items(items, theme, window, cx);
        });
    } else {
        *popups = notify::open_popups_window(cx, state, items).await;
    }
}

fn is_handle_open<V: 'static>(cx: &mut AsyncApp, handle: WindowHandle<V>) -> bool {
    let target: gpui::AnyWindowHandle = handle.into();
    cx.update(|cx| cx.windows().contains(&target))
}

fn is_panel_open(cx: &mut AsyncApp, active: &Option<ActiveWindow>, panel: Panel) -> bool {
    let Some(current) = active.as_ref() else {
        return false;
    };
    if !current.panel().same_kind(panel) {
        return false;
    }
    match current {
        ActiveWindow::Launcher(h) => is_handle_open(cx, *h),
        ActiveWindow::Process(h) => is_handle_open(cx, *h),
        ActiveWindow::Notify(h) => is_handle_open(cx, *h),
        ActiveWindow::Clip(h) => is_handle_open(cx, *h),
        ActiveWindow::Ai(h) => is_handle_open(cx, *h),
        ActiveWindow::Wallpaper(h) => is_handle_open(cx, *h),
        ActiveWindow::Binds(h) => is_handle_open(cx, *h),
        ActiveWindow::Language(h) => is_handle_open(cx, *h),
        ActiveWindow::AiCode(h) => is_handle_open(cx, *h),
        ActiveWindow::Menu(h) => is_handle_open(cx, *h),
        ActiveWindow::Welcome(h) => is_handle_open(cx, *h),
        ActiveWindow::Emoji(h) => is_handle_open(cx, *h),
        ActiveWindow::Volume(h) => is_handle_open(cx, *h),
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
        ActiveWindow::Wallpaper(h) => {
            let _ = h.update(cx, |_, window, _| window.remove_window());
        }
        ActiveWindow::Binds(h) => {
            let _ = h.update(cx, |_, window, _| window.remove_window());
        }
        ActiveWindow::Language(h) => {
            let _ = h.update(cx, |_, window, _| window.remove_window());
        }
        ActiveWindow::AiCode(h) => {
            let _ = h.update(cx, |_, window, _| window.remove_window());
        }
        ActiveWindow::Menu(h) => {
            let _ = h.update(cx, |_, window, _| window.remove_window());
        }
        ActiveWindow::Welcome(h) => {
            let _ = h.update(cx, |_, window, _| window.remove_window());
        }
        ActiveWindow::Emoji(h) => {
            let _ = h.update(cx, |_, window, _| window.remove_window());
        }
        ActiveWindow::Volume(h) => {
            let _ = h.update(cx, |_, window, _| window.remove_window());
        }
    }
}

/// Temporizador residente que aplica fondos aleatorios según `wallpaper.toml`.
fn spawn_wallpaper_scheduler(cx: &mut AsyncApp) {
    cx.spawn(async move |cx: &mut AsyncApp| {
        let mut cfg = wallpaper::load_config();
        let mut last_mtime = wallpaper::config_mtime();
        let mut last_tick = Instant::now();

        loop {
            cx.background_executor()
                .timer(Duration::from_secs(10))
                .await;

            let mtime = wallpaper::config_mtime();
            if mtime != last_mtime {
                let next = wallpaper::load_config();
                if next.random_enabled != cfg.random_enabled
                    || next.interval_minutes != cfg.interval_minutes
                    || next.folder != cfg.folder
                {
                    last_tick = Instant::now();
                }
                cfg = next;
                last_mtime = mtime;
            }

            if cfg.random_enabled
                && last_tick.elapsed() >= Duration::from_secs(u64::from(cfg.interval_minutes) * 60)
            {
                let _ = cx
                    .background_executor()
                    .spawn(async { wallpaper::apply_random_from_config() })
                    .await;
                last_tick = Instant::now();
            }
        }
    })
    .detach();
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
        assert!(matches!(
            parse_daemon_cmd("notify:toggle"),
            Some(DaemonCmd::Toggle(Panel::Notify))
        ));
        assert!(matches!(
            parse_daemon_cmd("ai:open"),
            Some(DaemonCmd::Open(Panel::Ai))
        ));
        assert!(matches!(
            parse_daemon_cmd("process:close"),
            Some(DaemonCmd::Close(Panel::Process))
        ));
        assert!(matches!(
            parse_daemon_cmd("wallpaper:toggle"),
            Some(DaemonCmd::Toggle(Panel::Wallpaper))
        ));
        assert!(matches!(
            parse_daemon_cmd("binds:toggle"),
            Some(DaemonCmd::Toggle(Panel::Binds))
        ));
        assert!(matches!(
            parse_daemon_cmd("language:toggle"),
            Some(DaemonCmd::Toggle(Panel::Language))
        ));
        assert!(matches!(
            parse_daemon_cmd("aicode:toggle:ide"),
            Some(DaemonCmd::Toggle(Panel::AiCode("ide")))
        ));
        assert!(matches!(
            parse_daemon_cmd("welcome:toggle"),
            Some(DaemonCmd::Toggle(Panel::Welcome))
        ));
        assert!(matches!(
            parse_daemon_cmd("emoji:toggle"),
            Some(DaemonCmd::Toggle(Panel::Emoji))
        ));
        assert!(matches!(
            parse_daemon_cmd("volume:toggle"),
            Some(DaemonCmd::Toggle(Panel::Volume))
        ));
        assert!(matches!(
            parse_daemon_cmd("osd:sink"),
            Some(DaemonCmd::ShowOsd(AudioChannel::Sink))
        ));
        assert!(matches!(
            parse_daemon_cmd("osd:mic"),
            Some(DaemonCmd::ShowOsd(AudioChannel::Source))
        ));
        assert!(matches!(
            parse_daemon_cmd("popups:sync"),
            Some(DaemonCmd::SyncPopups)
        ));
        assert!(matches!(
            parse_daemon_cmd("clock:toggle"),
            Some(DaemonCmd::ToggleClock)
        ));
        assert!(matches!(
            parse_daemon_cmd("clock:open"),
            Some(DaemonCmd::OpenClock)
        ));
        assert!(matches!(
            parse_daemon_cmd("clock:close"),
            Some(DaemonCmd::CloseClock)
        ));
        assert!(matches!(
            parse_daemon_cmd("pomodoro:start:1500:300:4"),
            Some(DaemonCmd::StartPomodoro {
                focus: 1500,
                brk: 300,
                sessions: 4
            })
        ));
        assert!(matches!(
            parse_daemon_cmd("pomodoro:stop"),
            Some(DaemonCmd::StopPomodoro)
        ));
        assert!(matches!(
            parse_daemon_cmd("pomodoro:sync"),
            Some(DaemonCmd::SyncPomodoro)
        ));
        assert!(matches!(
            parse_daemon_cmd("toggle"),
            Some(DaemonCmd::Toggle(Panel::Launcher))
        ));
        assert!(parse_daemon_cmd("unknown:toggle").is_none());
    }
}
