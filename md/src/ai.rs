//! Subcomando `ai`: IA local — menú de modelos y servidores `llama-server`.
//!
//! Reemplaza a `llm_menu.sh` + el menú Quickshell. La lógica pura (catálogo de
//! modelos, nombres amigables, `models.env`) vive en `md_core::ai`; aquí se
//! orquesta: menús (`md_ui`), descargas (curl/aria2), procesos (`llama-server`
//! desacoplado con `setsid`), RAM y diagnóstico.
//!
//! Modelo de procesos (igual que el script original):
//! - `md ai toggle`/`start` muestran menús y lanzan `llama-server` desacoplado;
//!   cada servidor escribe su PID en `big.pid`/`small.pid` y `stop` los mata.
//! - Mientras se descarga, el PID de `curl`/`aria2c` queda en `download.pid`;
//!   pulsar el atajo otra vez lo mata y cancela la descarga.

use std::collections::HashSet;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

use clap::{Subcommand, ValueEnum};

use crate::menu::{MenuResult, run_entries};
use md_core::MenuEntry;

use crate::i18n::Texts;
use crate::util::notify_send;

// --- Constantes --------------------------------------------------------------
const RAM_MARGIN_GIB: u64 = 3;
const READY_TIMEOUT_SECS: u64 = 600;
const DL_CONNECTIONS: &str = "16";

/// Acción del subcomando `ai`.
#[derive(Debug, Clone, Subcommand)]
pub enum AiCommand {
    /// Mismo atajo: apaga los servidores, cancela la descarga o abre el menú.
    Toggle,
    /// Abre el menú e inicia los modelos elegidos.
    Start,
    /// Apaga los servidores (`chat`, `fim` o `all`).
    Stop {
        #[arg(value_enum, default_value = "all")]
        target: StopTarget,
    },
    /// Muestra qué está corriendo.
    Status,
    /// Diagnóstico: llama-server, red, Hugging Face, disco y RAM.
    Doctor,
    /// Arranque sin menús con los modelos de `models.env`.
    Up {
        #[arg(value_enum, default_value = "chat")]
        target: UpTarget,
        /// Modelo `.gguf` concreto para el chat (anula `CHAT_MODEL`).
        model: Option<String>,
    },
    /// Lista los modelos ya descargados (para `md ai dev`).
    #[command(name = "list-local")]
    ListLocal,
    /// Verifica y prepara el entorno global de Antigravity y plantillas.
    Config,
    /// Mide tokens/s reales con llama-bench.
    Bench {
        #[arg(value_enum, default_value = "chat")]
        target: UpTarget,
    },
    /// Proyecto nuevo desde la plantilla (git + GitHub opcional).
    New {
        name: String,
        #[arg(long)]
        public: bool,
        #[arg(long)]
        local: bool,
        #[arg(short = 'd', long)]
        desc: Option<String>,
    },
    /// Abre Antigravity (`antigravity`) o Antigravity IDE (`antigravity-ide`).
    Code {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
}

/// Qué servidor parar con `stop`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum StopTarget {
    Chat,
    Fim,
    All,
}

/// Qué servidores arrancar con `up`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum UpTarget {
    Chat,
    Fim,
    All,
}

/// Despacha el subcomando.
pub fn run(command: AiCommand) -> Result<(), Box<dyn std::error::Error>> {
    match command {
        AiCommand::Toggle => toggle(),
        AiCommand::Start => start(),
        AiCommand::Stop { target } => {
            stop(target);
            if target == StopTarget::All {
                let texts = Texts::load();
                notify(&texts, &texts.t("escritorio.ai_apagado"), "");
            }
            Ok(())
        }
        AiCommand::Status => status(),
        AiCommand::Doctor => {
            if !doctor()? {
                std::process::exit(1);
            }
            Ok(())
        }
        AiCommand::Up { target, model } => {
            if !up(target, model.as_deref())? {
                std::process::exit(1);
            }
            Ok(())
        }
        AiCommand::ListLocal => list_local(),
        AiCommand::Config => config(),
        AiCommand::Bench { target } => bench(target),
        AiCommand::New {
            name,
            public,
            local,
            desc,
        } => new_project(&name, public, local, desc.as_deref()),
        AiCommand::Code { args } => code(&args),
    }
}

// =============================================================================
// Rutas y entorno
// =============================================================================

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

fn cache_dir() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

fn state_dir() -> PathBuf {
    let user = std::env::var("USER").unwrap_or_default();
    runtime_dir().join(format!("llm-servers-{user}"))
}

fn log_dir() -> PathBuf {
    cache_dir().join("llm-servers")
}

fn conf_dir() -> PathBuf {
    config_dir().join("llm-toggle")
}

fn download_dir() -> PathBuf {
    home_dir().join("models")
}

fn model_dirs() -> Vec<PathBuf> {
    let home = home_dir();
    vec![
        home.join("models"),
        home.join(".cache/llama.cpp"),
        home.join(".cache/huggingface/hub"),
    ]
}

fn big_pid_file() -> PathBuf {
    state_dir().join("big.pid")
}

fn small_pid_file() -> PathBuf {
    state_dir().join("small.pid")
}

fn prompt_pid_file() -> PathBuf {
    state_dir().join("prompt.pid")
}

fn download_pid_file() -> PathBuf {
    state_dir().join("download.pid")
}

fn download_info_file() -> PathBuf {
    state_dir().join("download.info")
}

fn last_file() -> PathBuf {
    conf_dir().join("last")
}

fn big_log() -> PathBuf {
    log_dir().join("big.log")
}

fn small_log() -> PathBuf {
    log_dir().join("small.log")
}

fn download_log() -> PathBuf {
    log_dir().join("download.log")
}

fn menu_log() -> PathBuf {
    log_dir().join("menu.log")
}

fn models_env_path() -> PathBuf {
    std::env::var_os("AI_ENV")
        .map(PathBuf::from)
        .unwrap_or_else(|| config_dir().join("ai/models.env"))
}

fn hf_base() -> String {
    std::env::var("HF_BASE").unwrap_or_else(|_| "https://huggingface.co".to_owned())
}

/// Carga `models.env` (si existe) con los valores por defecto de `llm_menu.sh`.
fn load_models_env() -> md_core::ModelsEnv {
    let get = |name: &str| std::env::var(name).ok();
    match std::fs::read_to_string(models_env_path()) {
        Ok(text) => md_core::parse_models_env(&text, &get),
        Err(_) => md_core::ModelsEnv::default(),
    }
}

// =============================================================================
// Notificaciones y menús
// =============================================================================

fn notify(texts: &Texts, summary: &str, body: &str) {
    notify_send(&texts.t("escritorio.ai_titulo"), 6000, summary, body);
}

/// Muestra un menú de una columna y devuelve la etiqueta elegida (`None` si se
/// cancela con Esc).
fn choose(title: &str, labels: &[String]) -> Option<String> {
    let entries: Vec<MenuEntry> = labels
        .iter()
        .map(|label| MenuEntry::new(label.clone()))
        .collect();
    let prompt = if title.is_empty() { "🤖" } else { title };
    match run_entries(
        &entries, prompt, false, false, false, None, None, None, None,
    )
    .ok()?
    {
        MenuResult::Selected(index) => labels.get(index).cloned(),
        _ => None,
    }
}

// =============================================================================
// Procesos (servidores y descarga)
// =============================================================================

fn pid_exists(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

fn read_pid_file(path: &Path) -> Option<u32> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

fn is_running(pid_file: &Path) -> bool {
    read_pid_file(pid_file).is_some_and(pid_exists)
}

fn command_exists(name: &str) -> bool {
    Command::new("sh")
        .args(["-c", &format!("command -v {name} >/dev/null 2>&1")])
        .status()
        .is_ok_and(|status| status.success())
}

/// Detiene el servidor cuyo PID está en `pid_file` (SIGTERM, luego SIGKILL).
fn stop_server(pid_file: &Path) {
    let Some(pid) = read_pid_file(pid_file) else {
        let _ = std::fs::remove_file(pid_file);
        return;
    };
    if pid_exists(pid) {
        let _ = Command::new("kill").arg(pid.to_string()).status();
        for _ in 0..40 {
            if !pid_exists(pid) {
                break;
            }
            sleep(Duration::from_millis(250));
        }
        if pid_exists(pid) {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
        }
    }
    let _ = std::fs::remove_file(pid_file);
}

/// Redirige stdout y stderr de `cmd` a `log` (en modo anexo).
fn append_log(cmd: &mut Command, log: &Path) {
    if let Ok(file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        && let Ok(stderr) = file.try_clone()
    {
        cmd.stdout(Stdio::from(file)).stderr(Stdio::from(stderr));
    }
}

/// ¿Esta versión de `llama-server` conoce `--device`?
fn supports_device_flag() -> bool {
    Command::new("llama-server")
        .arg("--help")
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).contains("--device"))
        .unwrap_or(false)
}

/// Parámetros de un servidor `llama-server` que arranca [`start_server`].
struct ServerSpec<'a> {
    pid_file: &'a Path,
    model: &'a str,
    port: u16,
    ctx: u32,
    threads: u32,
    log: &'a Path,
    ngl: &'a str,
    jinja: bool,
}

/// Arranca `llama-server` desacoplado (el PID se escribe desde el propio
/// proceso con `setsid` + `sh -c`, igual que el script original).
fn start_server(spec: &ServerSpec) -> Result<(), Box<dyn std::error::Error>> {
    let mut args: Vec<String> = vec![
        "-m".to_owned(),
        spec.model.to_owned(),
        "--alias".to_owned(),
        md_core::friendly_name(spec.model),
        "--host".to_owned(),
        "127.0.0.1".to_owned(),
        "--port".to_owned(),
        spec.port.to_string(),
        "-c".to_owned(),
        spec.ctx.to_string(),
        "-t".to_owned(),
        spec.threads.to_string(),
    ];
    if spec.ngl == "0" {
        args.push("-ngl".to_owned());
        args.push("0".to_owned());
        if supports_device_flag() {
            args.push("--device".to_owned());
            args.push("none".to_owned());
        }
    } else if !spec.ngl.is_empty() {
        args.push("-ngl".to_owned());
        args.push(spec.ngl.to_owned());
    }
    if spec.jinja {
        args.push("--jinja".to_owned());
    }

    let _ = std::fs::remove_file(spec.pid_file);
    let _ = std::fs::create_dir_all(spec.log.parent().unwrap_or_else(|| Path::new("/tmp")));

    let mut cmd = Command::new("setsid");
    cmd.arg("sh")
        .arg("-c")
        .arg("echo $$ > \"$1\"; shift; exec \"$@\"")
        .arg("_")
        .arg(spec.pid_file)
        .arg("llama-server")
        .args(&args)
        .stdin(Stdio::null());
    append_log(&mut cmd, spec.log);

    let status = cmd.spawn()?.wait()?;
    if !status.success() {
        return Err(std::io::Error::other("setsid no pudo arrancar llama-server").into());
    }

    // Esperar a que el PID quede escrito (evita falsos "apagado a mano").
    for _ in 0..60 {
        if read_pid_file(spec.pid_file).is_some() {
            break;
        }
        sleep(Duration::from_millis(50));
    }
    Ok(())
}

/// Estado de la espera a que el servidor responda en `port`.
enum WaitOutcome {
    Ready,
    Timeout,
    Stopped,
    Died,
}

fn wait_ready(port: u16, pid_file: &Path) -> WaitOutcome {
    let mut elapsed = 0u64;
    while elapsed < READY_TIMEOUT_SECS {
        if !pid_file.exists() {
            return WaitOutcome::Stopped;
        }
        match read_pid_file(pid_file) {
            Some(pid) if pid_exists(pid) => {}
            _ => return WaitOutcome::Died,
        }
        if Command::new("curl")
            .args(["-sf", "--max-time", "2"])
            .arg(format!("http://127.0.0.1:{port}/health"))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
        {
            return WaitOutcome::Ready;
        }
        sleep(Duration::from_secs(2));
        elapsed += 2;
    }
    WaitOutcome::Timeout
}

fn tail_text(log: &Path, empty_label: &str) -> String {
    let Ok(text) = std::fs::read_to_string(log) else {
        return empty_label.to_owned();
    };
    let lines: Vec<&str> = text.lines().collect();
    let tail: Vec<&str> = lines.iter().rev().take(2).rev().copied().collect();
    if tail.is_empty() {
        empty_label.to_owned()
    } else {
        tail.join(" ")
    }
}

// =============================================================================
// Memoria y disco
// =============================================================================

/// Valor de una clave de `/proc/meminfo` (en bytes).
fn meminfo_kib(key: &str) -> u64 {
    let Ok(text) = std::fs::read_to_string("/proc/meminfo") else {
        return 0;
    };
    for line in text.lines() {
        if let Some((name, value)) = line.split_once(':')
            && name == key
        {
            let kib = value
                .split_whitespace()
                .next()
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
            return kib * 1024;
        }
    }
    0
}

fn mem_available() -> u64 {
    meminfo_kib("MemAvailable")
}

fn mem_total() -> u64 {
    meminfo_kib("MemTotal")
}

fn file_size(path: &Path) -> u64 {
    std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0)
}

/// Espacio realmente ocupado en disco (con `du`, para archivos dispersos de aria2).
fn disk_bytes(path: &Path) -> u64 {
    if !path.exists() {
        return 0;
    }
    Command::new("du")
        .args(["-B1"])
        .arg(path)
        .output()
        .ok()
        .map(|out| String::from_utf8_lossy(&out.stdout).to_string())
        .and_then(|text| text.split_whitespace().next().and_then(|v| v.parse().ok()))
        .unwrap_or(0)
}

fn free_space(path: &Path) -> Option<u64> {
    let out = Command::new("df")
        .args(["--output=avail", "-B1"])
        .arg(path)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .last()?
        .trim()
        .parse()
        .ok()
}

// =============================================================================
// Descarga de modelos (curl/aria2, reanudable)
// =============================================================================

fn remote_size(url: &str) -> u64 {
    let out = Command::new("curl")
        .args(["-sIL", "--max-time", "30"])
        .arg(url)
        .output()
        .ok();
    let Some(out) = out else { return 0 };
    let mut result = 0u64;
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let lower = line.trim().to_ascii_lowercase();
        if let Some(value) = lower.strip_prefix("content-length:")
            && let Ok(size) = value.trim().parse::<u64>()
        {
            result = size;
        }
    }
    result
}

/// Ejecuta la descarga y devuelve el código de salida (`-1` = cancelada con
/// señal). Escribe el PID de `curl`/`aria2c` en `download.pid` para poder
/// cancelarla con el atajo.
fn run_download(url: &str, part: &Path, tool: &str, file: &str) -> i32 {
    let mut cmd = if tool == "aria2c" {
        let mut cmd = Command::new("aria2c");
        cmd.args([
            "-c",
            "-x",
            DL_CONNECTIONS,
            "-s",
            DL_CONNECTIONS,
            "-k",
            "8M",
            "--file-allocation=none",
            "--disk-cache=64M",
            "--max-tries=5",
            "--retry-wait=3",
            "--connect-timeout=20",
            "--auto-file-renaming=false",
            "--allow-overwrite=true",
            "--summary-interval=0",
            "--console-log-level=warn",
            "--download-result=hide",
            "-d",
        ])
        .arg(download_dir())
        .arg("-o")
        .arg(format!("{file}.part"))
        .arg(url);
        cmd
    } else {
        let mut cmd = Command::new("curl");
        cmd.args([
            "-L",
            "--fail",
            "--retry",
            "5",
            "--retry-delay",
            "3",
            "--retry-all-errors",
            "--connect-timeout",
            "20",
            "-C",
            "-",
            "-sS",
            "-o",
        ])
        .arg(part)
        .arg(url);
        cmd
    };
    append_log(&mut cmd, &download_log());
    cmd.stdin(Stdio::null());

    let Ok(mut child) = cmd.spawn() else {
        return 1;
    };
    let _ = std::fs::create_dir_all(state_dir());
    let _ = std::fs::write(download_pid_file(), child.id().to_string());

    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let _ = std::fs::remove_file(download_pid_file());
                if status.success() {
                    return 0;
                }
                if status.code().is_none() {
                    return -1; // matada con señal (cancelada con el atajo)
                }
                return status.code().unwrap_or(1);
            }
            Ok(None) => sleep(Duration::from_secs(3)),
            Err(_) => {
                let _ = std::fs::remove_file(download_pid_file());
                return 1;
            }
        }
    }
}

/// Descarga `reference` (`dl:repo/archivo.gguf`) a `~/models`. Devuelve si quedó
/// completo. Notifica el resultado (salvo al cancelar, que ya avisa `toggle`).
fn download_model(texts: &Texts, reference: &str) -> bool {
    let repo = md_core::dl_repo(reference);
    let file = md_core::dl_file(reference);
    let url = format!("{}/{}/resolve/main/{}", hf_base(), repo, file);
    let dest = download_dir().join(&file);
    let part = download_dir().join(format!("{file}.part"));

    if std::fs::create_dir_all(download_dir()).is_err() {
        let dir = download_dir().display().to_string();
        notify(
            texts,
            &texts.t_fill("escritorio.ai_sin_crear_dir", &[("dir", &dir)]),
            &texts.t("escritorio.ai_sin_crear_dir_cuerpo"),
        );
        return false;
    }

    let mut total = remote_size(&url);
    if total < 1048576 {
        total = md_core::preset_bytes(reference);
    }
    let have = disk_bytes(&part);
    let need = total.saturating_sub(have);

    if let Some(free) = free_space(&download_dir())
        && need > 0
        && free < need
    {
        let dir = download_dir().display().to_string();
        notify(
            texts,
            &texts.t_fill("escritorio.ai_sin_espacio", &[("archivo", &file)]),
            &texts.t_fill(
                "escritorio.ai_sin_espacio_cuerpo",
                &[
                    ("necesito", &md_core::gib(need)),
                    ("libre", &md_core::gib(free)),
                    ("dir", &dir),
                ],
            ),
        );
        return false;
    }

    let tool = if command_exists("aria2c") {
        "aria2c"
    } else {
        "curl"
    };
    let conexiones = if tool == "aria2c" {
        texts.t_fill("escritorio.ai_conexiones_multi", &[("n", DL_CONNECTIONS)])
    } else {
        texts.t("escritorio.ai_conexion_unica")
    };
    notify(
        texts,
        &texts.t_fill(
            "escritorio.ai_descargando",
            &[("modelo", &md_core::friendly_name(&file))],
        ),
        &texts.t_fill(
            "escritorio.ai_descarga_aviso",
            &[("total", &md_core::gib(total)), ("conexiones", &conexiones)],
        ),
    );

    let _ = std::fs::create_dir_all(state_dir());
    let _ = std::fs::write(download_info_file(), format!("{file}|{total}"));

    let part_aria2 = PathBuf::from(format!("{}.aria2", part.display()));
    let rc = if total > 0 && have >= total && !part_aria2.exists() {
        0
    } else {
        run_download(&url, &part, tool, &file)
    };
    let _ = std::fs::remove_file(download_info_file());

    match rc {
        -1 => return false, // cancelada: ya avisó `toggle`
        0 => {}
        code => {
            notify(
                texts,
                &texts.t_fill("escritorio.ai_descarga_fallo", &[("archivo", &file)]),
                &texts.t_fill(
                    "escritorio.ai_descarga_fallo_cuerpo",
                    &[
                        ("tool", tool),
                        ("codigo", &code.to_string()),
                        ("log", &download_log().display().to_string()),
                    ],
                ),
            );
            return false;
        }
    }

    let cur = std::fs::metadata(&part).map(|meta| meta.len()).unwrap_or(0);
    if total >= 1048576 && cur < total * 99 / 100 {
        notify(
            texts,
            &texts.t_fill("escritorio.ai_descarga_incompleta", &[("archivo", &file)]),
            &texts.t_fill(
                "escritorio.ai_descarga_incompleta_cuerpo",
                &[
                    ("actual", &md_core::gib(cur)),
                    ("total", &md_core::gib(total)),
                ],
            ),
        );
        return false;
    }
    if std::fs::rename(&part, &dest).is_err() {
        return false;
    }
    notify(
        texts,
        &texts.t("escritorio.ai_descargado"),
        &md_core::friendly_name(&file),
    );
    true
}

/// Deja la ruta local del `.gguf` (descargándolo si hace falta) o `None`.
fn resolve_ref(texts: &Texts, reference: &str) -> Option<String> {
    if reference.strip_prefix("dl:").is_some() {
        let path = download_dir().join(md_core::dl_file(reference));
        if path.is_file() {
            return Some(path.display().to_string());
        }
        if download_model(texts, reference) {
            return Some(path.display().to_string());
        }
        return None;
    }
    Some(reference.to_owned())
}

// =============================================================================
// Descubrir modelos
// =============================================================================

/// Una entrada del menú de modelos (descargado o descargable).
#[allow(dead_code)]
struct ModelEntry {
    label: String,
    reference: String,
    category: String,
    local: bool,
}

fn find_gguf_files(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        // `file_type` no sigue enlaces: evita ciclos en el caché de Hugging Face.
        let is_dir = entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false);
        if is_dir {
            find_gguf_files(&path, depth + 1, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("gguf") {
            files.push(path);
        }
    }
    files.sort();
    out.extend(files);
}

/// ¿Es un trozo posterior de un modelo partido en varios archivos?
fn is_non_first_split(base: &str) -> bool {
    let Some(stem) = base.strip_suffix(".gguf") else {
        return false;
    };
    let mut parts = stem.rsplit('-');
    let total = parts.next().unwrap_or("");
    let sep = parts.next().unwrap_or("");
    let index = parts.next().unwrap_or("");
    sep == "of"
        && total.len() == 5
        && total.bytes().all(|b| b.is_ascii_digit())
        && index.len() == 5
        && index.bytes().all(|b| b.is_ascii_digit())
        && index != "00001"
}

fn preset_category<'a>(presets: &'a [md_core::Preset], filename: &str) -> Option<&'a str> {
    presets
        .iter()
        .find(|preset| preset.file == filename)
        .map(|preset| preset.category.as_str())
}

/// Escanea los directorios de modelos y el catálogo, y devuelve las entradas
/// del menú (primero las descargadas, luego las descargables).
#[allow(dead_code)]
fn scan_models() -> Vec<ModelEntry> {
    let presets = md_core::presets();
    let mut entries: Vec<ModelEntry> = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut have_file: HashSet<String> = HashSet::new();
    let total = mem_total();

    for dir in model_dirs() {
        if !dir.is_dir() {
            continue;
        }
        let mut files = Vec::new();
        find_gguf_files(&dir, 0, &mut files);
        for file in files {
            let base = file
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            if base.to_lowercase().contains("mmproj") || is_non_first_split(&base) {
                continue;
            }
            let real = std::fs::canonicalize(&file).unwrap_or_else(|_| file.clone());
            if !seen.insert(real) {
                continue;
            }
            have_file.insert(base.clone());
            let bytes = file_size(&file);
            let category = preset_category(&presets, &base)
                .unwrap_or(md_core::CAT_LOCAL)
                .to_owned();
            let label = format!(
                "✔ {}  [{} GB]{}{}",
                md_core::friendly_name(&file.display().to_string()),
                md_core::gib(bytes),
                md_core::agent_tag(&base),
                md_core::ram_warn(bytes, total),
            );
            entries.push(ModelEntry {
                label,
                reference: file.display().to_string(),
                category,
                local: true,
            });
        }
    }

    for preset in &presets {
        if have_file.contains(&preset.file) {
            continue;
        }
        let mut extra = String::new();
        let part = download_dir().join(format!("{}.part", preset.file));
        if part.exists() {
            extra = format!(", a medias: {} GB", md_core::gib(disk_bytes(&part)));
        }
        let bytes = (preset.size_gib * md_core::GIB as f64) as u64;
        let label = format!(
            "⬇ {}  [~{:.1}{} GB] — {}{}{}",
            preset.label,
            preset.size_gib,
            extra,
            preset.note,
            md_core::agent_tag(&preset.file),
            md_core::ram_warn(bytes, total),
        );
        entries.push(ModelEntry {
            label,
            reference: format!("dl:{}/{}", preset.repo, preset.file),
            category: preset.category.clone(),
            local: false,
        });
    }

    entries
}

/// Bytes de una referencia (archivo local o `dl:…`).
fn ref_bytes(reference: &str) -> u64 {
    if reference.starts_with("dl:") {
        let path = download_dir().join(md_core::dl_file(reference));
        if path.is_file() {
            return file_size(&path);
        }
        return md_core::preset_bytes(reference);
    }
    file_size(Path::new(reference))
}

// =============================================================================
// Selección de modelos (menú de dos niveles)
// =============================================================================

#[allow(dead_code)]
enum Filter {
    None,
    Category(String),
    Downloaded,
    All,
}

/// Menú de dos niveles (categoría → modelo). Devuelve la referencia elegida
/// (`"-"` = ninguno) o `None` al cancelar. `first` coloca una categoría primero.
#[allow(dead_code)]
fn pick_model(
    texts: &Texts,
    title: &str,
    first: Option<&str>,
    entries: &[ModelEntry],
) -> Option<String> {
    let none = texts.t("escritorio.ai_ninguno");
    let back = texts.t("escritorio.ai_volver");
    let all_label = texts.t("escritorio.ai_todos");
    let dl_label = texts.t("escritorio.ai_descargados");

    loop {
        // --- nivel 1: categorías ---
        let mut lines: Vec<(String, Filter)> = vec![(none.clone(), Filter::None)];
        let mut categories: Vec<(String, usize)> = Vec::new();
        for cat in md_core::CATEGORIES
            .iter()
            .copied()
            .chain(std::iter::once(md_core::CAT_LOCAL))
        {
            let count = entries.iter().filter(|entry| entry.category == cat).count();
            if count > 0 {
                categories.push((cat.to_owned(), count));
            }
        }
        if let Some(first) = first
            && let Some((cat, count)) = categories.iter().find(|(cat, _)| cat == first)
        {
            lines.push((format!("{cat}  ({count})"), Filter::Category(cat.clone())));
        }
        for (cat, count) in &categories {
            if Some(cat.as_str()) == first {
                continue;
            }
            lines.push((format!("{cat}  ({count})"), Filter::Category(cat.clone())));
        }
        let local_count = entries.iter().filter(|entry| entry.local).count();
        if local_count > 0 {
            lines.push((format!("{dl_label}  ({local_count})"), Filter::Downloaded));
        }
        lines.push((format!("{all_label}  ({})", entries.len()), Filter::All));

        let labels: Vec<String> = lines.iter().map(|(label, _)| label.clone()).collect();
        let choice = choose(title, &labels)?;
        let Some((_, filter)) = lines.iter().find(|(label, _)| *label == choice) else {
            continue;
        };

        let indices: Vec<usize> = match filter {
            Filter::None => return Some("-".to_owned()),
            Filter::Category(cat) => entries
                .iter()
                .enumerate()
                .filter(|(_, entry)| &entry.category == cat)
                .map(|(index, _)| index)
                .collect(),
            Filter::Downloaded => entries
                .iter()
                .enumerate()
                .filter(|(_, entry)| entry.local)
                .map(|(index, _)| index)
                .collect(),
            Filter::All => (0..entries.len()).collect(),
        };

        // --- nivel 2: modelos de esa categoría ---
        let mut labels = vec![back.clone()];
        labels.extend(indices.iter().map(|&index| entries[index].label.clone()));
        let choice = choose(title, &labels)?;
        if choice == back {
            continue;
        }
        if let Some(&index) = indices
            .iter()
            .find(|&&index| entries[index].label == choice)
        {
            return Some(entries[index].reference.clone());
        }
        return None;
    }
}

#[allow(dead_code)]
fn pick_context(texts: &Texts) -> Option<u32> {
    let options = [
        (texts.t("escritorio.ai_ctx_16k"), 16384u32),
        (texts.t("escritorio.ai_ctx_8k"), 8192),
        (texts.t("escritorio.ai_ctx_4k"), 4096),
        (texts.t("escritorio.ai_ctx_32k"), 32768),
    ];
    let labels: Vec<String> = options.iter().map(|(label, _)| label.clone()).collect();
    let choice = choose(&texts.t("escritorio.ai_contexto_titulo"), &labels)?;
    options
        .iter()
        .find(|(label, _)| *label == choice)
        .map(|(_, value)| *value)
}

#[allow(dead_code)]
fn label_or_none(reference: &str, none_label: &str) -> String {
    if reference == "-" {
        none_label.to_owned()
    } else {
        md_core::friendly_name(reference)
    }
}

fn last_entry_valid(reference: &str) -> bool {
    reference == "-" || reference.starts_with("dl:") || Path::new(reference).is_file()
}

fn read_last() -> Option<(String, String, u32)> {
    let text = std::fs::read_to_string(last_file()).ok()?;
    let mut lines = text.lines();
    let big = lines.next().unwrap_or("-").to_owned();
    let small = lines.next().unwrap_or("-").to_owned();
    let ctx = lines
        .next()
        .and_then(|line| line.parse().ok())
        .unwrap_or(16384);
    Some((big, small, ctx))
}

fn write_last(big: &str, small: &str, ctx: u32) {
    let _ = std::fs::create_dir_all(conf_dir());
    let _ = std::fs::write(last_file(), format!("{big}\n{small}\n{ctx}\n"));
}

// =============================================================================
// Comandos
// =============================================================================

fn check_deps(texts: &Texts) -> bool {
    let mut missing: Vec<&str> = Vec::new();
    for cmd in ["llama-server", "curl"] {
        if !command_exists(cmd) {
            missing.push(cmd);
        }
    }
    if missing.is_empty() {
        return true;
    }
    let programas = missing.join(" ");
    notify(
        texts,
        &texts.t("escritorio.ai_faltan_programas"),
        &texts.t_fill(
            "escritorio.ai_faltan_programas_cuerpo",
            &[("programas", &programas)],
        ),
    );
    false
}

fn stop(target: StopTarget) {
    match target {
        StopTarget::Chat => stop_server(&big_pid_file()),
        StopTarget::Fim => stop_server(&small_pid_file()),
        StopTarget::All => {
            stop_server(&big_pid_file());
            stop_server(&small_pid_file());
        }
    }
}

#[allow(dead_code)]
fn prompt_alive() -> bool {
    read_pid_file(&prompt_pid_file()).is_some_and(pid_exists)
}

#[allow(dead_code)]
fn cancel_prompt() {
    if let Some(pid) = read_pid_file(&prompt_pid_file()) {
        let _ = Command::new("kill").arg(pid.to_string()).status();
    }
    let _ = std::fs::remove_file(prompt_pid_file());
}

#[allow(dead_code)]
fn write_prompt_pid() {
    let _ = std::fs::create_dir_all(state_dir());
    let _ = std::fs::write(prompt_pid_file(), std::process::id().to_string());
}

#[allow(dead_code)]
fn clear_prompt_pid() {
    let _ = std::fs::remove_file(prompt_pid_file());
}

/// Mismo atajo: alterna el panel lateral izquierdo de LLM en el demonio GPUI.
fn toggle() -> Result<(), Box<dyn std::error::Error>> {
    crate::ui_host::trigger_or_spawn("ai:toggle", "ai")
}

/// Abre el panel lateral izquierdo de LLM en el demonio GPUI.
fn start() -> Result<(), Box<dyn std::error::Error>> {
    crate::ui_host::trigger_or_spawn("ai:open", "ai")
}

/// Estado en tiempo real de los servidores locales, descarga y memoria.
#[derive(Debug, Clone)]
pub(crate) struct AiRuntimeStatus {
    pub(crate) chat_running: bool,
    pub(crate) fim_running: bool,
    pub(crate) chat_port: u16,
    pub(crate) fim_port: u16,
    pub(crate) mem_avail: u64,
    pub(crate) disk_free: u64,
    pub(crate) downloading: Option<(String, u64, u64)>,
}

fn localized_preset_note(texts: &Texts, preset: &md_core::Preset) -> String {
    match md_core::preset_note_key(&preset.file) {
        Some(key) => texts.t(key),
        None => preset.note.clone(),
    }
}

/// Construye el catálogo completo de modelos descargados y descargables.
pub(crate) fn build_catalog(texts: &Texts) -> Vec<md_core::AiCatalogItem> {
    let presets = md_core::presets();
    let mut items = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut have_file: HashSet<String> = HashSet::new();
    let total = mem_total();

    for dir in model_dirs() {
        if !dir.is_dir() {
            continue;
        }
        let mut files = Vec::new();
        find_gguf_files(&dir, 0, &mut files);
        for file in files {
            let base = file
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            if base.to_lowercase().contains("mmproj") || is_non_first_split(&base) {
                continue;
            }
            let real = std::fs::canonicalize(&file).unwrap_or_else(|_| file.clone());
            if !seen.insert(real) {
                continue;
            }
            have_file.insert(base.clone());
            let bytes = file_size(&file);
            let category = preset_category(&presets, &base)
                .unwrap_or(md_core::CAT_LOCAL)
                .to_owned();
            let note = presets
                .iter()
                .find(|p| p.file == base)
                .map(|p| localized_preset_note(texts, p))
                .unwrap_or_else(|| file.display().to_string());
            let is_fim = category == md_core::CAT_FIM;
            let reference = file.display().to_string();

            items.push(md_core::AiCatalogItem {
                name: md_core::friendly_name(&reference),
                reference,
                file_name: base.clone(),
                category,
                note,
                size_bytes: bytes,
                partial_bytes: 0,
                downloaded: true,
                is_fim,
                agent_capable: md_core::classify_agent_capability(&base),
                heavy_for_ram: !md_core::ram_warn(bytes, total).is_empty(),
            });
        }
    }

    for preset in &presets {
        if have_file.contains(&preset.file) {
            continue;
        }
        let part = download_dir().join(format!("{}.part", preset.file));
        let partial_bytes = if part.exists() { disk_bytes(&part) } else { 0 };
        let size_bytes = (preset.size_gib * md_core::GIB as f64) as u64;
        let is_fim = preset.category == md_core::CAT_FIM;

        items.push(md_core::AiCatalogItem {
            name: preset.label.clone(),
            reference: format!("dl:{}/{}", preset.repo, preset.file),
            file_name: preset.file.clone(),
            category: preset.category.clone(),
            note: localized_preset_note(texts, preset),
            size_bytes,
            partial_bytes,
            downloaded: false,
            is_fim,
            agent_capable: md_core::classify_agent_capability(&preset.file),
            heavy_for_ram: !md_core::ram_warn(size_bytes, total).is_empty(),
        });
    }

    items
}

/// Consulta el estado vivo de los procesos `llama-server`, descarga y recursos.
pub(crate) fn runtime_status() -> AiRuntimeStatus {
    let env = load_models_env();
    let downloading = if read_pid_file(&download_pid_file()).is_some_and(pid_exists) {
        std::fs::read_to_string(download_info_file())
            .ok()
            .and_then(|raw| {
                let (file, total_s) = raw.trim().split_once('|')?;
                let total = total_s.parse::<u64>().unwrap_or(0);
                let part = download_dir().join(format!("{file}.part"));
                let current = disk_bytes(&part);
                Some((md_core::friendly_name(file), current, total))
            })
    } else {
        None
    };

    AiRuntimeStatus {
        chat_running: is_running(&big_pid_file()),
        fim_running: is_running(&small_pid_file()),
        chat_port: env.chat_port,
        fim_port: env.fim_port,
        mem_avail: mem_available(),
        disk_free: free_space(&download_dir()).unwrap_or(0),
        downloading,
    }
}

/// Lee la última selección guardada (`chat`, `fim`, `ctx`) o cae a `models.env`.
pub(crate) fn read_saved_selection() -> (String, String, u32) {
    if let Some((big, small, ctx)) = read_last() {
        let b = if last_entry_valid(&big) {
            big
        } else {
            "-".to_owned()
        };
        let s = if last_entry_valid(&small) {
            small
        } else {
            "-".to_owned()
        };
        return (b, s, ctx);
    }
    let env = load_models_env();
    let b = if !env.chat_model.is_empty() && Path::new(&env.chat_model).is_file() {
        env.chat_model
    } else {
        "-".to_owned()
    };
    let s = if !env.fim_model.is_empty() && Path::new(&env.fim_model).is_file() {
        env.fim_model
    } else {
        "-".to_owned()
    };
    (b, s, env.chat_ctx)
}

pub(crate) fn save_selection(big: &str, small: &str, ctx: u32) {
    write_last(big, small, ctx);
}

/// Inicia la descarga de un modelo en un hilo independiente.
pub(crate) fn spawn_install_model(texts: Texts, reference: String) {
    if read_pid_file(&download_pid_file()).is_some_and(pid_exists) {
        return;
    }
    std::thread::spawn(move || {
        let _ = download_model(&texts, &reference);
    });
}

/// Cancela la descarga activa y limpia su estado temporal.
pub(crate) fn cancel_active_download(texts: &Texts) {
    if let Some(pid) = read_pid_file(&download_pid_file())
        && pid_exists(pid)
    {
        let _ = Command::new("kill").arg(pid.to_string()).status();
        let _ = std::fs::remove_file(download_pid_file());
        let _ = std::fs::remove_file(download_info_file());
        notify(
            texts,
            &texts.t("escritorio.ai_descarga_cancelada"),
            &texts.t("escritorio.ai_descarga_cancelada_cuerpo"),
        );
    }
}

/// Detiene todos los servidores `llama-server` en segundo plano.
pub(crate) fn spawn_stop_servers(texts: Texts) {
    std::thread::spawn(move || {
        stop(StopTarget::All);
        notify(
            &texts,
            &texts.t("escritorio.ai_apagado"),
            &texts.t("escritorio.ai_apagado_cuerpo"),
        );
    });
}

/// Arranca Chat y/o FIM en segundo plano (descargando antes si hace falta).
pub(crate) fn spawn_start_servers(texts: Texts, big: String, small: String, ctx: u32) {
    write_last(&big, &small, ctx);
    std::thread::spawn(move || {
        let env = load_models_env();
        if !check_deps(&texts) {
            return;
        }
        if is_running(&big_pid_file()) || is_running(&small_pid_file()) {
            notify(&texts, &texts.t("escritorio.ai_ya_activo"), "");
            return;
        }
        if big == "-" && small == "-" {
            notify(&texts, &texts.t("escritorio.ai_sin_modelos"), "");
            return;
        }

        let mut big_path = "-".to_owned();
        let mut small_path = "-".to_owned();
        if big != "-" {
            let Some(path) = resolve_ref(&texts, &big) else {
                return;
            };
            big_path = path;
        }
        if small != "-" {
            let Some(path) = resolve_ref(&texts, &small) else {
                return;
            };
            small_path = path;
        }

        notify(
            &texts,
            &texts.t("escritorio.ai_iniciando"),
            &texts.t("escritorio.ai_cargando"),
        );

        let mut ports: Vec<u16> = Vec::new();
        let mut pid_files: Vec<PathBuf> = Vec::new();
        let mut logs: Vec<PathBuf> = Vec::new();
        let mut names: Vec<String> = Vec::new();

        if big_path != "-" {
            let log = big_log();
            if start_server(&ServerSpec {
                pid_file: &big_pid_file(),
                model: &big_path,
                port: env.chat_port,
                ctx,
                threads: env.threads,
                log: &log,
                ngl: &env.ngl,
                jinja: true,
            })
            .is_ok()
            {
                ports.push(env.chat_port);
                pid_files.push(big_pid_file());
                logs.push(log);
                names.push(format!(
                    "{} → {}",
                    texts.t_fill(
                        "escritorio.ai_panel_chat_slot",
                        &[("puerto", &env.chat_port.to_string())],
                    ),
                    md_core::friendly_name(&big)
                ));
            }
        }
        if small_path != "-" {
            let log = small_log();
            if start_server(&ServerSpec {
                pid_file: &small_pid_file(),
                model: &small_path,
                port: env.fim_port,
                ctx: env.fim_ctx,
                threads: env.fim_threads,
                log: &log,
                ngl: &env.ngl,
                jinja: false,
            })
            .is_ok()
            {
                ports.push(env.fim_port);
                pid_files.push(small_pid_file());
                logs.push(log);
                names.push(format!(
                    "{} → {}",
                    texts.t_fill(
                        "escritorio.ai_panel_fim_slot",
                        &[("puerto", &env.fim_port.to_string())],
                    ),
                    md_core::friendly_name(&small)
                ));
            }
        }

        let mut ok_lines = Vec::new();
        let mut fail_lines = Vec::new();
        for i in 0..ports.len() {
            match wait_ready(ports[i], &pid_files[i]) {
                WaitOutcome::Ready => ok_lines.push(names[i].clone()),
                WaitOutcome::Stopped => return,
                WaitOutcome::Died => {
                    let _ = std::fs::remove_file(&pid_files[i]);
                    let detalle = tail_text(&logs[i], &texts.t("escritorio.ai_sin_detalle"));
                    fail_lines.push(texts.t_fill(
                        "escritorio.ai_servidor_cerro",
                        &[("nombre", &names[i]), ("detalle", &detalle)],
                    ));
                }
                WaitOutcome::Timeout => fail_lines.push(texts.t_fill(
                    "escritorio.ai_servidor_sin_respuesta",
                    &[
                        ("nombre", &names[i]),
                        ("log", &logs[i].display().to_string()),
                    ],
                )),
            }
        }

        if fail_lines.is_empty() {
            notify(
                &texts,
                &texts.t("escritorio.ai_listo"),
                &ok_lines.join("\n"),
            );
        } else {
            notify(
                &texts,
                &texts.t("escritorio.ai_problemas"),
                &fail_lines.join("\n"),
            );
        }
    });
}

/// Flujo CLI clásico de preguntas conservado solo como referencia interna.
#[allow(dead_code)]
fn legacy_start_cli() -> Result<(), Box<dyn std::error::Error>> {
    let texts = Texts::load();
    let env = load_models_env();

    if !check_deps(&texts) {
        return Ok(());
    }
    if is_running(&big_pid_file()) || is_running(&small_pid_file()) {
        notify(&texts, &texts.t("escritorio.ai_ya_activo"), "");
        return Ok(());
    }

    write_prompt_pid();

    let entries = scan_models();
    let mut big = "-".to_owned();
    let mut small = "-".to_owned();
    let mut ctx: u32 = 16384;

    if let Some((last_big, last_small, last_ctx)) = read_last()
        && last_entry_valid(&last_big)
        && last_entry_valid(&last_small)
    {
        let repeat = texts.t_fill(
            "escritorio.ai_repetir",
            &[
                (
                    "chat",
                    &label_or_none(&last_big, &texts.t("escritorio.ai_sin_chat")),
                ),
                (
                    "fim",
                    &label_or_none(&last_small, &texts.t("escritorio.ai_sin_fim")),
                ),
                ("ctx", &last_ctx.to_string()),
            ],
        );
        let manual = texts.t("escritorio.ai_manual");
        let labels = vec![repeat.clone(), manual];
        match choose(&texts.t("escritorio.ai_titulo"), &labels) {
            Some(choice) if choice == repeat => {
                big = last_big;
                small = last_small;
                ctx = last_ctx;
            }
            Some(_) => {}
            None => {
                clear_prompt_pid();
                return Ok(());
            }
        }
    }

    if big == "-" {
        let chat_title = texts.t_fill(
            "escritorio.ai_chat_titulo",
            &[("puerto", &env.chat_port.to_string())],
        );
        let Some(big_ref) = pick_model(&texts, &chat_title, Some(md_core::CAT_CODE), &entries)
        else {
            clear_prompt_pid();
            return Ok(());
        };
        big = big_ref;

        let fim_title = texts.t_fill(
            "escritorio.ai_fim_titulo",
            &[("puerto", &env.fim_port.to_string())],
        );
        let Some(small_ref) = pick_model(&texts, &fim_title, Some(md_core::CAT_FIM), &entries)
        else {
            clear_prompt_pid();
            return Ok(());
        };
        small = small_ref;

        if big != "-" {
            let Some(context) = pick_context(&texts) else {
                clear_prompt_pid();
                return Ok(());
            };
            ctx = context;
        }
    }

    if big == "-" && small == "-" {
        notify(&texts, &texts.t("escritorio.ai_sin_modelos"), "");
        clear_prompt_pid();
        return Ok(());
    }

    // --- ¿Cabe en RAM? ---
    let mut need = RAM_MARGIN_GIB * md_core::GIB;
    if big != "-" {
        need += ref_bytes(&big);
    }
    if small != "-" {
        need += ref_bytes(&small);
    }
    let avail = mem_available();
    if need > avail {
        let title = texts.t_fill(
            "escritorio.ai_ram_titulo",
            &[
                ("necesito", &md_core::gib(need)),
                ("libre", &md_core::gib(avail)),
            ],
        );
        let labels = vec![
            texts.t("escritorio.ai_continuar"),
            texts.t("escritorio.ai_cancelar"),
        ];
        match choose(&title, &labels) {
            Some(choice) if choice == labels[0] => {}
            _ => {
                clear_prompt_pid();
                return Ok(());
            }
        }
    }

    write_last(&big, &small, ctx);

    // --- Descargar lo que falte (el atajo cancela) ---
    clear_prompt_pid();
    let mut big_path = "-".to_owned();
    let mut small_path = "-".to_owned();
    if big != "-" {
        let Some(path) = resolve_ref(&texts, &big) else {
            return Ok(());
        };
        big_path = path;
    }
    if small != "-" {
        let Some(path) = resolve_ref(&texts, &small) else {
            return Ok(());
        };
        small_path = path;
    }

    notify(
        &texts,
        &texts.t("escritorio.ai_iniciando"),
        &texts.t("escritorio.ai_cargando"),
    );

    let mut ports: Vec<u16> = Vec::new();
    let mut pid_files: Vec<PathBuf> = Vec::new();
    let mut logs: Vec<PathBuf> = Vec::new();
    let mut names: Vec<String> = Vec::new();

    if big_path != "-" {
        let log = big_log();
        start_server(&ServerSpec {
            pid_file: &big_pid_file(),
            model: &big_path,
            port: env.chat_port,
            ctx,
            threads: env.threads,
            log: &log,
            ngl: &env.ngl,
            jinja: true,
        })?;
        ports.push(env.chat_port);
        pid_files.push(big_pid_file());
        logs.push(log);
        names.push(format!(
            "{} → {}",
            texts.t_fill(
                "escritorio.ai_panel_chat_slot",
                &[("puerto", &env.chat_port.to_string())],
            ),
            md_core::friendly_name(&big)
        ));
    }
    if small_path != "-" {
        let log = small_log();
        start_server(&ServerSpec {
            pid_file: &small_pid_file(),
            model: &small_path,
            port: env.fim_port,
            ctx: env.fim_ctx,
            threads: env.fim_threads,
            log: &log,
            ngl: &env.ngl,
            jinja: false,
        })?;
        ports.push(env.fim_port);
        pid_files.push(small_pid_file());
        logs.push(log);
        names.push(format!(
            "{} → {}",
            texts.t_fill(
                "escritorio.ai_panel_fim_slot",
                &[("puerto", &env.fim_port.to_string())],
            ),
            md_core::friendly_name(&small)
        ));
    }

    let mut ok_lines: Vec<String> = Vec::new();
    let mut fail_lines: Vec<String> = Vec::new();
    for i in 0..ports.len() {
        match wait_ready(ports[i], &pid_files[i]) {
            WaitOutcome::Ready => ok_lines.push(names[i].clone()),
            WaitOutcome::Stopped => {
                clear_prompt_pid();
                return Ok(());
            }
            WaitOutcome::Died => {
                let _ = std::fs::remove_file(&pid_files[i]);
                let detalle = tail_text(&logs[i], &texts.t("escritorio.ai_sin_detalle"));
                fail_lines.push(texts.t_fill(
                    "escritorio.ai_servidor_cerro",
                    &[("nombre", &names[i]), ("detalle", &detalle)],
                ));
            }
            WaitOutcome::Timeout => fail_lines.push(texts.t_fill(
                "escritorio.ai_servidor_sin_respuesta",
                &[
                    ("nombre", &names[i]),
                    ("log", &logs[i].display().to_string()),
                ],
            )),
        }
    }

    if fail_lines.is_empty() {
        notify(
            &texts,
            &texts.t("escritorio.ai_listo"),
            &ok_lines.join("\n"),
        );
    } else {
        notify(
            &texts,
            &texts.t("escritorio.ai_problemas"),
            &fail_lines.join("\n"),
        );
    }
    Ok(())
}

/// Muestra qué está corriendo (salida de terminal, en español).
fn status() -> Result<(), Box<dyn std::error::Error>> {
    let env = load_models_env();
    let mut any = false;
    if is_running(&big_pid_file()) {
        println!(
            "chat         :{}   PID {}",
            env.chat_port,
            read_pid_file(&big_pid_file()).unwrap_or(0)
        );
        any = true;
    }
    if is_running(&small_pid_file()) {
        println!(
            "autocomplete :{}   PID {}",
            env.fim_port,
            read_pid_file(&small_pid_file()).unwrap_or(0)
        );
        any = true;
    }
    if read_pid_file(&download_pid_file()).is_some_and(pid_exists) {
        println!("descargando… (log: {})", download_log().display());
        any = true;
    }
    if !any {
        println!("apagado");
    }
    Ok(())
}

/// Código HTTP de una URL (con `curl`, opcionalmente HEAD + seguir redirecciones).
fn http_code(url: &str, head: bool, max_time: u32) -> u16 {
    let mut cmd = Command::new("curl");
    cmd.args([
        "-s",
        "-o",
        "/dev/null",
        "-w",
        "%{http_code}",
        "--max-time",
        &max_time.to_string(),
    ]);
    if head {
        cmd.args(["-I", "-L"]);
    }
    cmd.arg(url);
    cmd.output()
        .ok()
        .and_then(|out| String::from_utf8_lossy(&out.stdout).trim().parse().ok())
        .unwrap_or(0)
}

fn llama_server_version() -> String {
    let out = Command::new("llama-server").arg("--version").output().ok();
    let Some(out) = out else {
        return "instalado".to_owned();
    };
    let mut text = String::from_utf8_lossy(&out.stdout).to_string();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    text.lines()
        .find(|line| line.to_lowercase().contains("version"))
        .unwrap_or("instalado")
        .to_owned()
}

/// Diagnóstico para instalaciones nuevas (salida de terminal, en español).
fn doctor() -> Result<bool, Box<dyn std::error::Error>> {
    let mut problems = 0u32;
    println!("== LLM local: diagnóstico ==");

    if command_exists("llama-server") {
        println!("✔ llama-server: {}", llama_server_version());
        if supports_device_flag() {
            println!("✔ --device soportado (CPU pura con NGL=0)");
        } else {
            println!("· --device no existe en esta versión (se omite solo)");
        }
    } else {
        println!("✘ llama-server no está instalado (paquete llama-cpp)");
        problems += 1;
    }

    if command_exists("aria2c") {
        println!("✔ aria2c: descargas con {DL_CONNECTIONS} conexiones en paralelo");
    } else {
        println!(
            "· aria2c no instalado: se descarga con 1 conexión (instala el paquete aria2 para más velocidad)"
        );
    }

    {
        let cmd = "curl";
        if command_exists(cmd) {
            println!("✔ {cmd}");
        } else {
            println!("✘ falta {cmd}");
            problems += 1;
        }
    }

    let code = http_code(&hf_base(), false, 15);
    if matches!(code, 200 | 301 | 302) {
        println!("✔ Hugging Face responde (HTTP {code})");
    } else {
        println!(
            "✘ No se puede llegar a {} (HTTP {}). Revisa red, DNS, proxy o certificados (ca-certificates).",
            hf_base(),
            if code == 0 {
                "sin respuesta".to_owned()
            } else {
                code.to_string()
            }
        );
        problems += 1;
    }

    for preset in md_core::presets() {
        let url = format!("{}/{}/resolve/main/{}", hf_base(), preset.repo, preset.file);
        let code = http_code(&url, true, 20);
        if code == 200 {
            println!(
                "✔ {} existe en Hugging Face (~{:.1} GB)",
                preset.file, preset.size_gib
            );
        } else {
            println!(
                "✘ {} → HTTP {} (el archivo cambió de nombre o no hay red)",
                preset.file,
                if code == 0 {
                    "sin respuesta".to_owned()
                } else {
                    code.to_string()
                }
            );
            problems += 1;
        }
    }

    let _ = std::fs::create_dir_all(download_dir());
    let free = free_space(&download_dir()).unwrap_or(0);
    println!(
        "· Espacio libre en {}: {} GB",
        download_dir().display(),
        md_core::gib(free)
    );
    println!("· RAM libre: {} GB", md_core::gib(mem_available()));
    println!(
        "· Logs: {} | {} | {} | {}",
        menu_log().display(),
        download_log().display(),
        big_log().display(),
        small_log().display()
    );

    if problems == 0 {
        println!("Todo en orden.");
    } else {
        println!("Problemas encontrados: {problems}");
    }
    Ok(problems == 0)
}

/// Arranque sin menús desde `models.env` (salida de terminal, en español).
fn up(target: UpTarget, model: Option<&str>) -> Result<bool, Box<dyn std::error::Error>> {
    let env = load_models_env();
    let mut chat_model = env.chat_model.clone();
    if let Some(model) = model {
        chat_model = model.to_owned();
    }
    let (want_chat, want_fim) = match target {
        UpTarget::Chat => (true, false),
        UpTarget::Fim => (false, true),
        UpTarget::All => (true, true),
    };

    for cmd in ["llama-server", "curl"] {
        if !command_exists(cmd) {
            eprintln!("Falta '{cmd}' (paquete llama-cpp / curl).");
            return Ok(false);
        }
    }

    let mut need = RAM_MARGIN_GIB * md_core::GIB;
    if want_chat && !is_running(&big_pid_file()) {
        if !Path::new(&chat_model).is_file() {
            eprintln!(
                "No existe CHAT_MODEL: '{chat_model}'. Edita {} o descárgalo con el menú (SUPER+ALT+SHIFT+L).",
                models_env_path().display()
            );
            return Ok(false);
        }
        need += file_size(Path::new(&chat_model));
    }
    if want_fim && !is_running(&small_pid_file()) {
        if !Path::new(&env.fim_model).is_file() {
            eprintln!(
                "No existe FIM_MODEL: '{}'. Edita {} o descárgalo con el menú (SUPER+ALT+SHIFT+L).",
                env.fim_model,
                models_env_path().display()
            );
            return Ok(false);
        }
        need += file_size(Path::new(&env.fim_model));
    }

    let avail = mem_available();
    if need > avail && std::env::var("AI_FORCE").as_deref() != Ok("1") {
        eprintln!(
            "Hacen falta ~{} GB y hay {} GB libres. Cierra apps o baja CHAT_CTX en {} (o AI_FORCE=1 para forzar).",
            md_core::gib(need),
            md_core::gib(avail),
            models_env_path().display()
        );
        return Ok(false);
    }

    let mut ports: Vec<u16> = Vec::new();
    let mut pid_files: Vec<PathBuf> = Vec::new();
    let mut logs: Vec<PathBuf> = Vec::new();
    let mut names: Vec<String> = Vec::new();

    if want_chat {
        if is_running(&big_pid_file()) {
            println!("chat ya está activo en :{}", env.chat_port);
        } else {
            let log = big_log();
            start_server(&ServerSpec {
                pid_file: &big_pid_file(),
                model: &chat_model,
                port: env.chat_port,
                ctx: env.chat_ctx,
                threads: env.threads,
                log: &log,
                ngl: &env.ngl,
                jinja: true,
            })?;
            ports.push(env.chat_port);
            pid_files.push(big_pid_file());
            logs.push(log);
            names.push(format!(
                "chat :{} (ctx {}, {} hilos)",
                env.chat_port, env.chat_ctx, env.threads
            ));
        }
    }
    if want_fim {
        if is_running(&small_pid_file()) {
            println!("autocompletado ya está activo en :{}", env.fim_port);
        } else {
            let log = small_log();
            start_server(&ServerSpec {
                pid_file: &small_pid_file(),
                model: &env.fim_model,
                port: env.fim_port,
                ctx: env.fim_ctx,
                threads: env.fim_threads,
                log: &log,
                ngl: &env.ngl,
                jinja: false,
            })?;
            ports.push(env.fim_port);
            pid_files.push(small_pid_file());
            logs.push(log);
            names.push(format!(
                "autocompletado :{} (ctx {}, {} hilos)",
                env.fim_port, env.fim_ctx, env.fim_threads
            ));
        }
    }
    if ports.is_empty() {
        return Ok(true);
    }

    println!("Cargando el modelo en memoria (los grandes tardan un poco)…");
    let mut failed = false;
    for i in 0..ports.len() {
        match wait_ready(ports[i], &pid_files[i]) {
            WaitOutcome::Ready => println!("listo: {}", names[i]),
            WaitOutcome::Died => {
                let _ = std::fs::remove_file(&pid_files[i]);
                eprintln!("se cerró: {}. Últimas líneas del log:", names[i]);
                let _ = std::fs::read_to_string(&logs[i]).map(|text| {
                    for line in text.lines().rev().take(4).collect::<Vec<_>>().iter().rev() {
                        eprintln!("  {line}");
                    }
                });
                failed = true;
            }
            _ => {
                eprintln!("sin respuesta: {} (mira {})", names[i], logs[i].display());
                failed = true;
            }
        }
    }
    Ok(!failed)
}

/// Lista los modelos ya descargados que sirven para chat (para `md ai dev`).
/// Una línea por modelo: `categoría|ruta|nombre|bytes|etiqueta-agente`.
fn list_local() -> Result<(), Box<dyn std::error::Error>> {
    let entries = scan_models();
    for cat in md_core::CATEGORIES
        .iter()
        .copied()
        .chain(std::iter::once(md_core::CAT_LOCAL))
    {
        if cat == md_core::CAT_FIM {
            continue;
        }
        for entry in entries
            .iter()
            .filter(|entry| entry.local && entry.category == cat)
        {
            let base = Path::new(&entry.reference)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            println!(
                "{}|{}|{}|{}|{}",
                cat,
                entry.reference,
                md_core::friendly_name(&entry.reference),
                ref_bytes(&entry.reference),
                md_core::agent_tag(&base),
            );
        }
    }
    Ok(())
}

// ==============================================================================
// CONFIG (Antigravity + entorno local)
// ==============================================================================

fn gemini_config_dir() -> PathBuf {
    home_dir().join(".gemini/config")
}

fn ai_home() -> PathBuf {
    if let Some(dir) = std::env::var_os("MD_AI_DIR") {
        return PathBuf::from(dir);
    }
    let installed = home_dir().join(".local/bin/MinimalistDots_Rs/ai");
    if installed.join("templates/project").is_dir() {
        return installed;
    }
    home_dir().join(".config/ai")
}

fn config() -> Result<(), Box<dyn std::error::Error>> {
    let gemini_dir = gemini_config_dir();
    std::fs::create_dir_all(&gemini_dir)?;

    let tpl = ai_home().join("templates/project");
    let models = models_env_path();

    println!("== Entorno Antigravity ==");
    println!("· Config global: {}", gemini_dir.display());
    println!(
        "{} Plantilla base: {}",
        if tpl.is_dir() { "✔" } else { "✘" },
        tpl.display()
    );
    println!(
        "{} Antigravity (antigravity)",
        if command_exists("antigravity") || command_exists("antigravity-app") {
            "✔"
        } else {
            "✘"
        }
    );
    println!(
        "{} Antigravity IDE (antigravity-ide)",
        if command_exists("antigravity-ide") {
            "✔"
        } else {
            "✘"
        }
    );
    println!(
        "{} Toolchain Python/Rust (uv + cargo)",
        if command_exists("uv") && command_exists("cargo") {
            "✔"
        } else {
            "✘"
        }
    );
    println!(
        "{} Motor OCI (docker / podman)",
        if command_exists("docker") || command_exists("podman") {
            "✔"
        } else {
            "·"
        }
    );
    println!(
        "{} models.env (LLM local): {}",
        if models.is_file() { "✔" } else { "·" },
        models.display()
    );
    Ok(())
}

// ==============================================================================
// BENCH
// ==============================================================================
fn bench(target: UpTarget) -> Result<(), Box<dyn std::error::Error>> {
    let env = load_models_env();
    let model = match target {
        UpTarget::Chat => env.chat_model.clone(),
        UpTarget::Fim => env.fim_model.clone(),
        UpTarget::All => env.chat_model.clone(),
    };
    if !command_exists("llama-bench") {
        eprintln!("no encuentro llama-bench (revisa el paquete llama-cpp).");
        return Ok(());
    }
    if !Path::new(&model).is_file() {
        eprintln!(
            "modelo no encontrado: '{}' (edita {})",
            model,
            models_env_path().display()
        );
        return Ok(());
    }
    // check servers running via status
    if is_running(&big_pid_file()) || is_running(&small_pid_file()) {
        eprintln!("hay servidores encendidos; ejecuta primero: md ai stop");
        return Ok(());
    }
    let _ = std::fs::create_dir_all(log_dir());
    let stamp = crate::util::now_stamp();
    let out = log_dir().join(format!("bench-{stamp}.md"));
    let threads = if target == UpTarget::Fim {
        env.fim_threads
    } else {
        env.threads
    };
    println!(
        "Midiendo {} con -t {},{} (CPU pura). Puede tardar varios minutos...",
        model,
        threads,
        threads * 2
    );
    let mut cmd = Command::new("llama-bench");
    cmd.args([
        "-m",
        &model,
        "-ngl",
        "0",
        "-t",
        &format!("{},{}", threads, threads * 2),
        "-p",
        "512",
        "-n",
        "128",
        "-o",
        "md",
    ]);
    if supports_device_flag() {
        cmd.args(["--device", "none"]);
    }
    let output = cmd.output()?;
    let _ = std::fs::write(&out, &output.stdout);
    let _ = std::io::Write::write_all(&mut std::io::stdout(), &output.stdout);
    println!();
    println!(
        "Guardado en {}  (pp = lectura del prompt, tg = generación; anota los tokens/s de tg).",
        out.display()
    );
    Ok(())
}

// ==============================================================================
// NEW (proyecto nuevo para Antigravity: Python + Rust + OCI)
// ==============================================================================

fn project_slug(name: &str) -> String {
    let mut slug: String = name
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    if slug.starts_with(|c: char| c.is_ascii_digit()) {
        slug.insert(0, '_');
    }
    slug
}

fn project_crate(name: &str) -> String {
    let mut crate_name: String = name
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    if crate_name.starts_with(|c: char| c.is_ascii_digit()) {
        crate_name.insert_str(0, "app-");
    }
    crate_name
}

fn is_template_text_file(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    if matches!(
        name,
        "Dockerfile" | "Dockerfile.dev" | ".gitignore" | ".dockerignore" | ".env.example"
    ) {
        return true;
    }
    matches!(
        path.extension().and_then(|e| e.to_str()),
        Some("md" | "py" | "pyi" | "rs" | "toml" | "yaml" | "yml" | "sh" | "json")
    )
}

fn replace_placeholders(dir: &Path, project: &str, slug: &str, crate_name: &str) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                replace_placeholders(&path, project, slug, crate_name);
            } else if is_template_text_file(&path)
                && let Ok(text) = std::fs::read_to_string(&path)
            {
                let rendered = text
                    .replace("__PROJECT_SLUG__", slug)
                    .replace("__PROJECT_CRATE__", crate_name)
                    .replace("__PROJECT__", project);
                let _ = std::fs::write(&path, rendered);
            }
        }
    }
}

fn new_project(
    name: &str,
    public: bool,
    local: bool,
    desc: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
    {
        eprintln!("el nombre solo puede llevar letras, números, punto, guion y guion bajo.");
        return Ok(());
    }
    let tpl = ai_home().join("templates/project");
    let tpl = if tpl.is_dir() {
        tpl
    } else {
        home_dir().join(".config/ai/templates/project")
    };
    if !tpl.is_dir() {
        eprintln!(
            "no encuentro la plantilla en {} (ejecuta el instalador).",
            tpl.display()
        );
        return Ok(());
    }
    let dir = std::env::current_dir()?.join(name);
    if dir.exists() {
        eprintln!("{} ya existe.", name);
        return Ok(());
    }
    let slug = project_slug(name);
    let crate_name = project_crate(name);

    std::fs::create_dir_all(&dir)?;
    copy_dir_all(&tpl, &dir)?;

    let placeholder_pkg = dir.join("src/__PROJECT_SLUG__");
    let target_pkg = dir.join("src").join(&slug);
    if placeholder_pkg.is_dir() && placeholder_pkg != target_pkg {
        std::fs::rename(&placeholder_pkg, &target_pkg)?;
    }

    replace_placeholders(&dir, name, &slug, &crate_name);

    // git init
    let _ = Command::new("git")
        .args(["init", "-q", "-b", "main"])
        .arg(&dir)
        .status();
    let _ = Command::new("git")
        .args(["-C"])
        .arg(&dir)
        .args(["add", "-A"])
        .status();
    let commit = Command::new("git")
        .args(["-C"])
        .arg(&dir)
        .args(["commit", "-q", "-m", "chore: estructura inicial (ai-new)"])
        .status();
    if !commit.is_ok_and(|s| s.success()) {
        eprintln!(
            "el proyecto quedó en ./{} pero el primer commit falló.",
            name
        );
        return Ok(());
    }
    println!("creado ./{}/ (rama main, primer commit hecho)", name);
    println!(
        "estructura: src/{slug}/ (kernel + modules) · crates/core + crates/native · .agents/skills"
    );

    if local {
        println!("modo --local: sin repo en GitHub.");
    } else if !command_exists("gh") {
        eprintln!("aviso: gh no está instalado; el proyecto queda solo local.");
    } else {
        let auth = Command::new("gh")
            .args(["auth", "status", "--hostname", "github.com"])
            .status();
        if !auth.is_ok_and(|s| s.success()) {
            eprintln!(
                "aviso: gh no tiene sesión; el proyecto queda solo local. Entra con: gh auth login"
            );
        } else {
            let visibility = if public { "--public" } else { "--private" };
            let source = format!("./{}", name);
            let mut args = vec![
                "repo",
                "create",
                name,
                visibility,
                "--source",
                &source,
                "--remote=origin",
                "--push",
            ];
            if let Some(d) = desc {
                args.push("--description");
                args.push(d);
            }
            println!("creando repo en GitHub y subiendo (puede tardar)...");
            let mut cmd = if command_exists("timeout") {
                let mut cmd = Command::new("timeout");
                cmd.arg("180").arg("gh");
                cmd
            } else {
                Command::new("gh")
            };
            let status = cmd.args(&args).status();
            match status {
                Ok(s) if s.success() => println!("repo creado en GitHub."),
                Ok(s) if s.code() == Some(124) => eprintln!(
                    "aviso: subir a GitHub tardó más de 180 s y se canceló; el proyecto queda local. Puedes subirlo después con `gh repo create {} --source=. --remote=origin --push`.",
                    name
                ),
                _ => eprintln!(
                    "aviso: no se pudo crear el repo en GitHub (¿ya existe '{}' en tu cuenta o falló la red?); queda local.",
                    name
                ),
            }
        }
    }
    println!();
    println!("siguiente:");
    println!("  1) cd {name} && uv sync");
    println!("  2) ./tools/verify.sh");
    println!("  3) ai-code   (abre Antigravity o Antigravity IDE)");
    Ok(())
}

fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_all(&src_path, &dst_path)?;
        } else {
            std::fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

// ==============================================================================
// CODE (Antigravity y Antigravity IDE con selector en ~/projects)
// ==============================================================================

fn projects_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("PROJECTS_DIR") {
        let path = PathBuf::from(dir);
        if !path.as_os_str().is_empty() {
            return path;
        }
    }
    home_dir().join("projects")
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ProjectEntry {
    name: String,
    path: PathBuf,
    label: String,
}

fn detect_project_badges(path: &Path) -> String {
    let mut tags: Vec<&'static str> = Vec::new();
    if path.join(".git").exists() {
        tags.push("git");
    }
    if path.join("pyproject.toml").is_file() {
        tags.push("Python");
    }
    if path.join("Cargo.toml").is_file() {
        tags.push("Rust");
    }
    if path.join("compose.yaml").is_file() || path.join("docker-compose.yml").is_file() {
        tags.push("OCI");
    }
    if tags.is_empty() {
        String::new()
    } else {
        format!("  [{}]", tags.join(" · "))
    }
}

fn scan_projects(dir: &Path) -> Vec<ProjectEntry> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut projects: Vec<ProjectEntry> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if !path.is_dir() {
                return None;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                return None;
            }
            let badges = detect_project_badges(&path);
            let label = format!("📁 {name}{badges}");
            Some(ProjectEntry { name, path, label })
        })
        .collect();
    projects.sort_by_key(|p| p.name.to_lowercase());
    projects
}

#[derive(Debug, Default, PartialEq, Eq)]
struct CodeArgs {
    tool: Option<String>,
    use_cwd: bool,
    detach: bool,
    extra: Vec<String>,
}

fn parse_code_args(args: &[String]) -> CodeArgs {
    let mut parsed = CodeArgs::default();
    for arg in args {
        match arg.as_str() {
            "--detach" | "--terminal" | "--float" => parsed.detach = true,
            "." => parsed.use_cwd = true,
            "app" | "antigravity" if parsed.tool.is_none() && parsed.extra.is_empty() => {
                parsed.tool = Some("antigravity".to_owned());
            }
            "ide" | "antigravity-ide" if parsed.tool.is_none() && parsed.extra.is_empty() => {
                parsed.tool = Some("ide".to_owned());
            }
            _ => parsed.extra.push(arg.clone()),
        }
    }
    parsed
}

fn pick_project_dir() -> Result<Option<PathBuf>, Box<dyn std::error::Error>> {
    let root = projects_dir();
    if !root.is_dir() {
        let _ = std::fs::create_dir_all(&root);
    }
    let projects = scan_projects(&root);
    if projects.is_empty() {
        let msg = format!(
            "No hay proyectos en {} (crea uno con ai-new o usa `ai-code .`).",
            root.display()
        );
        eprintln!("{msg}");
        notify_send("Antigravity Proyectos", 6000, &msg, "");
        return Ok(None);
    }

    let labels: Vec<String> = projects.iter().map(|p| p.label.clone()).collect();
    let prompt = format!("Proyectos ({})", root.display());
    let Some(choice) = choose(&prompt, &labels) else {
        println!("cancelado.");
        return Ok(None);
    };
    let selected = projects
        .into_iter()
        .find(|p| p.label == choice)
        .map(|p| p.path);
    Ok(selected)
}

pub(crate) struct ProjectItem {
    pub(crate) name: String,
    pub(crate) path: PathBuf,
    pub(crate) badges: Vec<&'static str>,
}

pub(crate) fn projects_dir_public() -> PathBuf {
    projects_dir()
}

pub(crate) fn list_projects() -> Vec<ProjectItem> {
    let root = projects_dir();
    if !root.is_dir() {
        let _ = std::fs::create_dir_all(&root);
    }
    scan_projects(&root)
        .into_iter()
        .map(|p| {
            let mut badges = Vec::new();
            if p.path.join(".git").exists() {
                badges.push("git");
            }
            if p.path.join("pyproject.toml").is_file() {
                badges.push("Python");
            }
            if p.path.join("Cargo.toml").is_file() {
                badges.push("Rust");
            }
            if p.path.join("compose.yaml").is_file() || p.path.join("docker-compose.yml").is_file()
            {
                badges.push("OCI");
            }
            ProjectItem {
                name: p.name,
                path: p.path,
                badges,
            }
        })
        .collect()
}

pub(crate) fn launch_project_gui(tool: &str, project_dir: &Path) {
    let _ = if tool == "ide" {
        code_ide(project_dir, &[], true)
    } else {
        code_antigravity(project_dir, &[])
    };
}

/// `ai-code [--detach] [antigravity|app|ide] [.] [args…]`:
/// Abre el selector nativo en GPUI encima de Ironbar salvo cuando se pasa `.` o argumentos extra.
fn code(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let parsed = parse_code_args(args);
    if !parsed.use_cwd && parsed.extra.is_empty() {
        let (cmd, initial) = match parsed.tool.as_deref() {
            Some("ide") => ("aicode:toggle:ide", "aicode:ide"),
            _ => ("aicode:toggle:antigravity", "aicode:antigravity"),
        };
        return crate::ui_host::trigger_or_spawn(cmd, initial);
    }
    let project_dir = if parsed.use_cwd {
        std::env::current_dir()?
    } else {
        match pick_project_dir()? {
            Some(dir) => dir,
            None => return Ok(()),
        }
    };

    let project_name = project_dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| project_dir.display().to_string());

    let tool = match parsed.tool {
        Some(tool) => tool,
        None => {
            let app_label = "Antigravity  (antigravity)".to_owned();
            let ide_label = "Antigravity IDE  (antigravity-ide)".to_owned();
            let labels = vec![app_label.clone(), ide_label];
            let prompt = format!("{project_name} — ¿qué entorno abrir?");
            match choose(&prompt, &labels) {
                Some(choice) if choice == app_label => "antigravity".to_owned(),
                Some(_) => "ide".to_owned(),
                None => {
                    println!("cancelado.");
                    return Ok(());
                }
            }
        }
    };

    let detach = parsed.detach || !std::io::stdin().is_terminal();
    if tool == "antigravity" {
        code_antigravity(&project_dir, &parsed.extra)
    } else {
        code_ide(&project_dir, &parsed.extra, detach)
    }
}

fn launch_detached(
    bin: &str,
    project_dir: &Path,
    args: &[String],
) -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = if command_exists("setsid") {
        let mut c = Command::new("setsid");
        c.arg(bin);
        c
    } else {
        Command::new(bin)
    };
    cmd.current_dir(project_dir)
        .arg(project_dir)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}

fn code_antigravity(project_dir: &Path, args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let bin = if command_exists("antigravity") {
        "antigravity"
    } else if command_exists("antigravity-app") {
        "antigravity-app"
    } else {
        let msg = "antigravity no está instalado o no está en PATH.";
        eprintln!("{msg}");
        notify_send("Antigravity", 6000, msg, "");
        return Ok(());
    };
    launch_detached(bin, project_dir, args)
}

fn code_ide(
    project_dir: &Path,
    args: &[String],
    detach: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    if !command_exists("antigravity-ide") {
        let msg = "antigravity-ide no está instalado o no está en PATH.";
        eprintln!("{msg}");
        notify_send("Antigravity IDE", 6000, msg, "");
        return Ok(());
    }
    if detach {
        return launch_detached("antigravity-ide", project_dir, args);
    }
    let status = Command::new("antigravity-ide")
        .current_dir(project_dir)
        .arg(project_dir)
        .args(args)
        .status()?;
    std::process::exit(status.code().unwrap_or(0));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_split_model_parts() {
        assert!(!is_non_first_split("modelo-Q4_K_M.gguf"));
        assert!(!is_non_first_split("modelo-00001-of-00005.gguf"));
        assert!(is_non_first_split("modelo-00002-of-00005.gguf"));
        assert!(!is_non_first_split("modelo.gguf"));
    }

    #[test]
    fn validates_last_selection() {
        assert!(last_entry_valid("-"));
        assert!(last_entry_valid("dl:repo/archivo.gguf"));
        assert!(!last_entry_valid("/ruta/que/no/existe.gguf"));
    }

    #[test]
    fn derives_project_slug_and_crate_names() {
        assert_eq!(project_slug("Mi-Proyecto.v2"), "mi_proyecto_v2");
        assert_eq!(project_crate("Mi_Proyecto.v2"), "mi-proyecto-v2");
        assert_eq!(project_slug("9lives"), "_9lives");
        assert_eq!(project_crate("9lives"), "app-9lives");
    }

    #[test]
    fn parses_code_args_and_dot_exception() {
        let empty: Vec<String> = Vec::new();
        assert_eq!(parse_code_args(&empty), CodeArgs::default());

        let dot = vec![".".to_owned()];
        assert_eq!(
            parse_code_args(&dot),
            CodeArgs {
                tool: None,
                use_cwd: true,
                detach: false,
                extra: Vec::new(),
            }
        );

        let app_dot = vec![
            "antigravity".to_owned(),
            ".".to_owned(),
            "--ozone-platform-hint=auto".to_owned(),
        ];
        assert_eq!(
            parse_code_args(&app_dot),
            CodeArgs {
                tool: Some("antigravity".to_owned()),
                use_cwd: true,
                detach: false,
                extra: vec!["--ozone-platform-hint=auto".to_owned()],
            }
        );

        let detach_ide = vec!["--detach".to_owned(), "ide".to_owned()];
        assert_eq!(
            parse_code_args(&detach_ide),
            CodeArgs {
                tool: Some("ide".to_owned()),
                use_cwd: false,
                detach: true,
                extra: Vec::new(),
            }
        );
    }

    #[test]
    fn scans_projects_and_skips_hidden_dirs() {
        let base = std::env::temp_dir().join(format!("md-ai-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let alpha = base.join("alpha");
        let beta = base.join("Beta");
        let hidden = base.join(".hidden");
        let _ = std::fs::create_dir_all(alpha.join(".git"));
        let _ = std::fs::write(alpha.join("pyproject.toml"), "");
        let _ = std::fs::write(alpha.join("Cargo.toml"), "");
        let _ = std::fs::create_dir_all(&beta);
        let _ = std::fs::create_dir_all(&hidden);

        let found = scan_projects(&base);
        let names: Vec<&str> = found.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["alpha", "Beta"]);
        assert_eq!(found[0].label, "📁 alpha  [git · Python · Rust]");
        assert_eq!(found[1].label, "📁 Beta");

        let _ = std::fs::remove_dir_all(&base);
    }
}
