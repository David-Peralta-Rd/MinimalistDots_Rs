//! Gestor de procesos: lectura pura de `/proc`, clasificación Visual/Fondo,
//! filtrado/ordenamiento y geometría adaptativa concéntrica sobre Ironbar.

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

use crate::fuzzy::score;

/// Un proceso listable en el gestor clásico (`ps`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessEntry {
    pub pid: u32,
    pub label: String,
}

/// Parsea la salida de `ps -o pid=,comm=,%mem=,%cpu= --sort=-%mem` (sin cabecera).
///
/// Cada línea es `PID COMM %MEM %CPU`; `COMM` es el nombre del ejecutable (sin
/// espacios). Las líneas sin PID numérico se ignoran (p. ej. la cabecera).
pub fn parse_ps(output: &str) -> Vec<ProcessEntry> {
    output
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let pid: u32 = fields.next()?.parse().ok()?;
            let comm = fields.next()?;
            let mem = fields.next().unwrap_or("");
            let cpu = fields.next().unwrap_or("");
            Some(ProcessEntry {
                pid,
                label: format!("⚙️  {comm} | RAM: {mem}% | CPU: {cpu}% (PID: {pid})"),
            })
        })
        .collect()
}

/// Clasificación de una tarea para filtrado visual en el gestor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskKind {
    Visual,
    Background,
}

/// Pestaña activa de filtrado de tareas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskFilter {
    Visual,
    Background,
    All,
}

impl TaskFilter {
    pub fn next(self) -> Self {
        match self {
            Self::Visual => Self::Background,
            Self::Background => Self::All,
            Self::All => Self::Visual,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            Self::Visual => Self::All,
            Self::Background => Self::Visual,
            Self::All => Self::Background,
        }
    }
}

/// Criterio principal de ordenamiento de tareas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskSort {
    Memory,
    Cpu,
}

impl TaskSort {
    pub fn toggle(self) -> Self {
        match self {
            Self::Memory => Self::Cpu,
            Self::Cpu => Self::Memory,
        }
    }
}

/// Datos extraídos de `/proc/<pid>/stat`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcStat {
    pub pid: u32,
    pub ppid: u32,
    pub comm: String,
    pub cpu_ticks: u64,
    pub starttime_ticks: u64,
    pub rss_kib: u64,
}

/// Parsea una línea de `/proc/<pid>/stat` tolerando espacios y paréntesis en `comm`.
pub fn parse_proc_stat(line: &str, page_size_kib: u64) -> Option<ProcStat> {
    let open = line.find('(')?;
    let close = line.rfind(')')?;
    if close <= open {
        return None;
    }

    let pid = line[..open].trim().parse::<u32>().ok()?;
    let comm = line[open + 1..close].to_owned();
    let rest: Vec<&str> = line[close + 1..].split_whitespace().collect();

    // Tras `)` los campos empiezan en el estado (índice 0):
    // 1=ppid, 11=utime, 12=stime, 19=starttime, 21=rss.
    let ppid = rest.get(1)?.parse::<u32>().ok()?;
    let utime = rest.get(11)?.parse::<u64>().ok()?;
    let stime = rest.get(12)?.parse::<u64>().ok()?;
    let starttime_ticks = rest.get(19)?.parse::<u64>().ok()?;
    let rss_pages = rest.get(21)?.parse::<i64>().ok()?;
    let rss_kib = (rss_pages.max(0) as u64).saturating_mul(page_size_kib);

    Some(ProcStat {
        pid,
        ppid,
        comm,
        cpu_ticks: utime.saturating_add(stime),
        starttime_ticks,
        rss_kib,
    })
}

/// Limpia `/proc/<pid>/cmdline` (separado por `\0`), quitando la ruta del binario
/// y truncando de forma segura en fronteras UTF-8.
pub fn clean_cmdline(raw: &[u8]) -> String {
    let mut parts = Vec::new();
    for (idx, chunk) in raw.split(|&b| b == 0).filter(|c| !c.is_empty()).enumerate() {
        let text = String::from_utf8_lossy(chunk);
        if idx == 0 {
            let base = text.rsplit('/').next().unwrap_or(&text);
            parts.push(base.to_owned());
        } else {
            parts.push(text.into_owned());
        }
    }
    let joined = parts.join(" ");
    let mut chars = joined.chars();
    let truncated: String = chars.by_ref().take(88).collect();
    if chars.next().is_some() {
        format!("{truncated}…")
    } else {
        truncated
    }
}

/// Muestra cruda de un proceso del usuario.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawProcSample {
    pub pid: u32,
    pub ppid: u32,
    pub comm: String,
    pub cmdline: String,
    pub rss_kib: u64,
    pub cpu_tenths: u32,
}

/// Ventana visual reportada por Hyprland (`j/clients`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisualWindow {
    pub pid: u32,
    pub app_class: String,
    pub title: String,
    pub workspace: String,
}

/// Parsea `hyprctl clients -j` conservando únicamente ventanas mapeadas y visibles.
pub fn parse_hypr_clients(json: &str) -> Vec<VisualWindow> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let Some(list) = value.as_array() else {
        return Vec::new();
    };

    list.iter()
        .filter_map(|client| {
            let mapped = client
                .get("mapped")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let hidden = client
                .get("hidden")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if !mapped || hidden {
                return None;
            }
            let pid = client.get("pid").and_then(|v| v.as_u64())? as u32;
            if pid == 0 {
                return None;
            }
            let class = client
                .get("class")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let initial_class = client
                .get("initialClass")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let app_class = if class.is_empty() {
                initial_class
            } else {
                class
            }
            .to_owned();
            let title = client
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_owned();
            let ws_obj = client.get("workspace");
            let workspace = ws_obj
                .and_then(|w| w.get("name"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .or_else(|| {
                    ws_obj
                        .and_then(|w| w.get("id"))
                        .and_then(|v| v.as_i64())
                        .map(|id| id.to_string())
                })
                .unwrap_or_default();

            Some(VisualWindow {
                pid,
                app_class,
                title,
                workspace,
            })
        })
        .collect()
}

/// Tarea ya clasificada y agregada lista para mostrar en la UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskItem {
    pub pid: u32,
    pub kind: TaskKind,
    pub name: String,
    pub subtitle: String,
    pub workspace: Option<String>,
    pub icon_key: String,
    pub rss_kib: u64,
    pub cpu_tenths: u32,
    pub process_count: usize,
}

/// Agrupa subprocesos bajo su ventana visual raíz y separa las tareas de fondo.
pub fn build_task_list(
    procs: &[RawProcSample],
    windows: &[VisualWindow],
    self_pid: u32,
) -> Vec<TaskItem> {
    let mut win_groups: BTreeMap<u32, (String, String, String, usize)> = BTreeMap::new();
    for win in windows {
        if win.pid == 0 || win.pid == self_pid {
            continue;
        }
        win_groups
            .entry(win.pid)
            .and_modify(|(_, _, _, count)| *count += 1)
            .or_insert_with(|| {
                (
                    win.app_class.clone(),
                    win.title.clone(),
                    win.workspace.clone(),
                    1,
                )
            });
    }

    let ppid_map: HashMap<u32, u32> = procs.iter().map(|p| (p.pid, p.ppid)).collect();
    let comm_map: HashMap<u32, &str> = procs.iter().map(|p| (p.pid, p.comm.as_str())).collect();

    let mut visual_totals: BTreeMap<u32, (u64, u32, usize)> = BTreeMap::new();
    let mut tasks = Vec::new();

    for p in procs {
        if p.pid == self_pid {
            continue;
        }
        if let Some(root_pid) = find_visual_ancestor(p.pid, &ppid_map, &win_groups) {
            let entry = visual_totals.entry(root_pid).or_insert((0, 0, 0));
            entry.0 = entry.0.saturating_add(p.rss_kib);
            entry.1 = entry.1.saturating_add(p.cpu_tenths);
            entry.2 += 1;
        } else {
            let subtitle = if p.cmdline.is_empty() {
                format!("PID {}", p.pid)
            } else {
                p.cmdline.clone()
            };
            tasks.push(TaskItem {
                pid: p.pid,
                kind: TaskKind::Background,
                name: p.comm.clone(),
                subtitle,
                workspace: None,
                icon_key: normalize_icon_key(&p.comm),
                rss_kib: p.rss_kib,
                cpu_tenths: p.cpu_tenths,
                process_count: 1,
            });
        }
    }

    for (root_pid, (app_class, title, ws, win_count)) in win_groups {
        let (rss_kib, cpu_tenths, proc_count) =
            visual_totals.get(&root_pid).copied().unwrap_or((0, 0, 1));
        let fallback_comm = comm_map.get(&root_pid).copied().unwrap_or("");
        let name = friendly_app_name(&app_class, fallback_comm);
        let subtitle = if win_count > 1 {
            format!("{title} (+{})", win_count - 1)
        } else if title.is_empty() {
            name.clone()
        } else {
            title
        };
        let icon_source = if app_class.is_empty() {
            fallback_comm
        } else {
            &app_class
        };
        tasks.push(TaskItem {
            pid: root_pid,
            kind: TaskKind::Visual,
            name,
            subtitle,
            workspace: (!ws.is_empty()).then_some(ws),
            icon_key: normalize_icon_key(icon_source),
            rss_kib,
            cpu_tenths,
            process_count: proc_count,
        });
    }

    tasks
}

fn find_visual_ancestor(
    start_pid: u32,
    ppid_map: &HashMap<u32, u32>,
    win_groups: &BTreeMap<u32, (String, String, String, usize)>,
) -> Option<u32> {
    let mut cur = start_pid;
    let mut visited = [0u32; 16];
    for idx in 0..visited.len() {
        if win_groups.contains_key(&cur) {
            return Some(cur);
        }
        visited[idx] = cur;
        let Some(&next) = ppid_map.get(&cur) else {
            break;
        };
        if next <= 1 || visited[..=idx].contains(&next) {
            break;
        }
        cur = next;
    }
    None
}

fn normalize_icon_key(raw: &str) -> String {
    let low = raw.trim().to_ascii_lowercase();
    match low.as_str() {
        "programing-terminal" => "foot".to_owned(),
        "brave-browser" => "brave-desktop".to_owned(),
        "antigravity-app" => "antigravity".to_owned(),
        other => other.to_owned(),
    }
}

fn friendly_app_name(app_class: &str, fallback_comm: &str) -> String {
    let base = if app_class.trim().is_empty() {
        fallback_comm.trim()
    } else {
        app_class.trim()
    };
    if base.is_empty() {
        return "App".to_owned();
    }
    let cleaned = base.strip_suffix("-app").unwrap_or(base);
    let mut chars = cleaned.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => cleaned.to_owned(),
    }
}

/// Filtra por pestaña/consulta difusa y ordena por RAM o CPU (descendente).
pub fn filter_and_sort_tasks(
    tasks: &[TaskItem],
    filter: TaskFilter,
    sort: TaskSort,
    query: &str,
) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    let has_query = !q.is_empty();

    let mut matched: Vec<(u8, u64, u32, String, usize)> = Vec::new();
    for (idx, task) in tasks.iter().enumerate() {
        let matches_kind = match filter {
            TaskFilter::Visual => task.kind == TaskKind::Visual,
            TaskFilter::Background => task.kind == TaskKind::Background,
            TaskFilter::All => true,
        };
        if !matches_kind {
            continue;
        }

        let relevance = if !has_query {
            0
        } else {
            let pid_hit = task.pid.to_string().contains(&q);
            let name_hit = score(&q, &task.name);
            let sub_hit = score(&q, &task.subtitle).map(|s| s.saturating_add(2));
            match (name_hit, pid_hit.then_some(1u8), sub_hit) {
                (Some(a), Some(b), Some(c)) => a.min(b).min(c),
                (Some(a), Some(b), None) => a.min(b),
                (Some(a), None, Some(c)) => a.min(c),
                (None, Some(b), Some(c)) => b.min(c),
                (Some(a), None, None) => a,
                (None, Some(b), None) => b,
                (None, None, Some(c)) => c,
                (None, None, None) => continue,
            }
        };

        let (primary, secondary) = match sort {
            TaskSort::Memory => (task.rss_kib, task.cpu_tenths),
            TaskSort::Cpu => (
                u64::from(task.cpu_tenths),
                task.rss_kib.min(u64::from(u32::MAX)) as u32,
            ),
        };
        matched.push((relevance, primary, secondary, task.name.to_lowercase(), idx));
    }

    matched.sort_unstable_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| b.2.cmp(&a.2))
            .then_with(|| a.3.cmp(&b.3))
            .then_with(|| tasks[a.4].pid.cmp(&tasks[b.4].pid))
    });

    matched.into_iter().map(|entry| entry.4).collect()
}

/// Formatea memoria en KiB a texto compacto legible (`KB` / `MB` / `GB`).
pub fn format_memory(rss_kib: u64) -> String {
    if rss_kib < 1024 {
        format!("{rss_kib} KB")
    } else if rss_kib < 1024 * 1024 {
        let mb = rss_kib as f64 / 1024.0;
        if mb < 100.0 {
            format!("{mb:.1} MB")
        } else {
            format!("{mb:.0} MB")
        }
    } else {
        format!("{:.2} GB", rss_kib as f64 / (1024.0 * 1024.0))
    }
}

/// Formatea décimas de porcentaje de CPU (`125` → `"12.5%"`).
pub fn format_cpu(cpu_tenths: u32) -> String {
    format!("{}.{}%", cpu_tenths / 10, cpu_tenths % 10)
}

/// Subrango deslizante de filas visibles manteniendo en vista la seleccionada.
pub fn visible_row_range(total: usize, selected: usize, max_rows: usize) -> Range<usize> {
    if total == 0 || max_rows == 0 {
        return 0..0;
    }
    let sel = selected.min(total - 1);
    let count = total.min(max_rows);
    let half = count / 2;
    let start = sel.saturating_sub(half).min(total - count);
    start..(start + count)
}

/// Geometría adaptativa con bordes concéntricos exactos posicionada sobre Ironbar:
/// `R_int = max(0, R_ext - P - B)` en cada nivel anidado.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProcessMetrics {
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
    pub header_height: f32,
    pub row_height: f32,
    pub icon_size: f32,
    pub footer_height: f32,
    pub font_size_normal: f32,
    pub font_size_small: f32,
    pub visible_rows: usize,
}

impl ProcessMetrics {
    /// Calcula medidas proporcionales a la pantalla evitando desbordes y solapar Ironbar.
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

        // Separación inferior para flotar limpio por encima de Ironbar.
        let bottom_margin = (h * 0.0575).round().clamp(48.0, 136.0);

        let radius_outer = (h * 0.0222).round().clamp(18.0, 42.0);
        let radius_inner = (radius_outer - frame_gap - outer_border).max(0.0);
        let radius_control = (radius_inner - inner_pad - inner_border).max(0.0);
        let radius_badge = (radius_control - row_pad - control_border).max(0.0);

        let window_width = (w * 0.36)
            .round()
            .clamp(380.0, (w * 0.90).max(380.0))
            .min(w * 0.92);
        let header_height = (h * 0.035).round().clamp(30.0, 56.0);
        let row_height = (h * 0.041).round().clamp(36.0, 64.0);
        let icon_size = (h * 0.022).round().clamp(18.0, 40.0);
        let footer_height = (h * 0.022).round().clamp(18.0, 36.0);
        let font_size_normal = (h * 0.0125).round().clamp(11.0, 21.0);
        let font_size_small = (h * 0.0105).round().clamp(9.5, 17.0);

        let chrome_y = 2.0 * (frame_gap + outer_border + inner_pad + inner_border);
        let max_panel_h = (h - bottom_margin - 20.0) * 0.78;
        let fixed_h = chrome_y + header_height + section_gap + section_gap + footer_height;
        let avail_list_h = (max_panel_h - fixed_h).max(row_height * 3.0);
        let visible_rows =
            (((avail_list_h + row_gap) / (row_height + row_gap)).floor() as usize).clamp(3, 7);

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
            header_height,
            row_height,
            icon_size,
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
    fn parses_ps_lines() {
        let output = "  123 firefox 5.2 1.1\n  456 code 3.0 0.4\n";
        let processes = parse_ps(output);
        assert_eq!(processes.len(), 2);
        assert_eq!(processes[0].pid, 123);
        assert_eq!(
            processes[0].label,
            "⚙️  firefox | RAM: 5.2% | CPU: 1.1% (PID: 123)"
        );
        assert_eq!(processes[1].pid, 456);
    }

    #[test]
    fn ignores_header_and_malformed_lines() {
        let output = "PID COMM %MEM %CPU\n  123 firefox 5.2 1.1\n  no-pid line\n";
        let processes = parse_ps(output);
        assert_eq!(processes.len(), 1);
        assert_eq!(processes[0].pid, 123);
    }

    #[test]
    fn handles_missing_cpu_column() {
        let output = "  123 firefox 5.2\n";
        let processes = parse_ps(output);
        assert_eq!(processes.len(), 1);
        assert_eq!(
            processes[0].label,
            "⚙️  firefox | RAM: 5.2% | CPU: % (PID: 123)"
        );
    }

    #[test]
    fn parses_proc_stat_with_spaces_and_parens_in_comm() -> Result<(), &'static str> {
        let line = "420 (my (app) worker) S 100 420 420 0 -1 4194304 10 0 0 0 150 45 0 0 20 0 4 0 98765 100000 512 18446744073709551615";
        let stat = parse_proc_stat(line, 4).ok_or("debe parsear stat")?;
        assert_eq!(stat.pid, 420);
        assert_eq!(stat.ppid, 100);
        assert_eq!(stat.comm, "my (app) worker");
        assert_eq!(stat.cpu_ticks, 195);
        assert_eq!(stat.starttime_ticks, 98765);
        assert_eq!(stat.rss_kib, 2048);
        Ok(())
    }

    #[test]
    fn cleans_cmdline_stripping_binary_dir() {
        let raw = b"/usr/lib/brave/brave\0--type=renderer\0--enable-gpu\0";
        assert_eq!(clean_cmdline(raw), "brave --type=renderer --enable-gpu");
        let long = vec![b'a'; 120];
        let cleaned = clean_cmdline(&long);
        assert!(cleaned.ends_with('…'));
        assert_eq!(cleaned.chars().count(), 89);
    }

    #[test]
    fn groups_child_processes_into_visual_window_and_separates_background() {
        let procs = vec![
            RawProcSample {
                pid: 100,
                ppid: 1,
                comm: "brave".to_owned(),
                cmdline: "brave".to_owned(),
                rss_kib: 102_400,
                cpu_tenths: 25,
            },
            RawProcSample {
                pid: 101,
                ppid: 100,
                comm: "brave".to_owned(),
                cmdline: "brave --type=renderer".to_owned(),
                rss_kib: 204_800,
                cpu_tenths: 80,
            },
            RawProcSample {
                pid: 200,
                ppid: 1,
                comm: "pipewire".to_owned(),
                cmdline: "pipewire".to_owned(),
                rss_kib: 12_000,
                cpu_tenths: 5,
            },
            RawProcSample {
                pid: 999,
                ppid: 1,
                comm: "md".to_owned(),
                cmdline: "md launcher --daemon".to_owned(),
                rss_kib: 50_000,
                cpu_tenths: 2,
            },
        ];
        let windows = vec![VisualWindow {
            pid: 100,
            app_class: "brave-browser".to_owned(),
            title: "Docs".to_owned(),
            workspace: "2".to_owned(),
        }];

        let tasks = build_task_list(&procs, &windows, 999);
        assert_eq!(tasks.len(), 2);

        let visual = tasks.iter().find(|t| t.kind == TaskKind::Visual);
        assert_eq!(visual.map(|t| t.pid), Some(100));
        assert_eq!(visual.map(|t| t.rss_kib), Some(307_200));
        assert_eq!(visual.map(|t| t.cpu_tenths), Some(105));
        assert_eq!(visual.map(|t| t.process_count), Some(2));
        assert_eq!(visual.map(|t| t.icon_key.as_str()), Some("brave-desktop"));

        let bg = tasks.iter().find(|t| t.kind == TaskKind::Background);
        assert_eq!(bg.map(|t| t.pid), Some(200));
    }

    #[test]
    fn filters_by_kind_query_and_sorts_by_memory_or_cpu() {
        let tasks = vec![
            TaskItem {
                pid: 10,
                kind: TaskKind::Visual,
                name: "Brave".to_owned(),
                subtitle: "Navegador".to_owned(),
                workspace: Some("1".to_owned()),
                icon_key: "brave-desktop".to_owned(),
                rss_kib: 300_000,
                cpu_tenths: 15,
                process_count: 4,
            },
            TaskItem {
                pid: 20,
                kind: TaskKind::Visual,
                name: "Foot".to_owned(),
                subtitle: "Terminal".to_owned(),
                workspace: Some("2".to_owned()),
                icon_key: "foot".to_owned(),
                rss_kib: 40_000,
                cpu_tenths: 120,
                process_count: 1,
            },
            TaskItem {
                pid: 30,
                kind: TaskKind::Background,
                name: "pipewire".to_owned(),
                subtitle: "pipewire".to_owned(),
                workspace: None,
                icon_key: "pipewire".to_owned(),
                rss_kib: 15_000,
                cpu_tenths: 5,
                process_count: 1,
            },
        ];

        assert_eq!(
            filter_and_sort_tasks(&tasks, TaskFilter::Visual, TaskSort::Memory, ""),
            vec![0, 1]
        );
        assert_eq!(
            filter_and_sort_tasks(&tasks, TaskFilter::Visual, TaskSort::Cpu, ""),
            vec![1, 0]
        );
        assert_eq!(
            filter_and_sort_tasks(&tasks, TaskFilter::Background, TaskSort::Memory, ""),
            vec![2]
        );
        assert_eq!(
            filter_and_sort_tasks(&tasks, TaskFilter::All, TaskSort::Memory, "30"),
            vec![2]
        );
    }

    #[test]
    fn process_metrics_are_concentric_and_above_ironbar() {
        for (w, h) in [
            (1024.0, 768.0),
            (1366.0, 768.0),
            (1920.0, 1080.0),
            (2560.0, 1440.0),
            (3840.0, 2160.0),
        ] {
            let m = ProcessMetrics::from_screen(w, h);
            let exp_inner = (m.radius_outer - m.frame_gap - m.outer_border).max(0.0);
            let exp_control = (m.radius_inner - m.inner_pad - m.inner_border).max(0.0);
            let exp_badge = (m.radius_control - m.row_pad - m.control_border).max(0.0);

            assert!((m.radius_inner - exp_inner).abs() < f32::EPSILON);
            assert!((m.radius_control - exp_control).abs() < f32::EPSILON);
            assert!((m.radius_badge - exp_badge).abs() < f32::EPSILON);
            assert!(m.bottom_margin >= 48.0);
            assert!(m.window_width <= w * 0.92);
            assert!(m.window_height + m.bottom_margin < h);
        }

        let hd = ProcessMetrics::from_screen(1920.0, 1080.0);
        assert!(hd.row_height >= 44.0);
        assert_eq!(format_memory(512), "512 KB");
        assert_eq!(format_memory(15_360), "15.0 MB");
        assert_eq!(format_memory(2_097_152), "2.00 GB");
        assert_eq!(format_cpu(125), "12.5%");
    }
}
