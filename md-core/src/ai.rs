//! Lógica pura de la IA local: catálogo de modelos descargables, nombres
//! "amigables", etiquetas de agente, avisos de RAM y parseo de `models.env`.
//!
//! Reemplaza la parte de datos de `llm_menu.sh`. Aquí no hay subprocesos ni
//! red: solo estructuras y funciones puras. La orquestación (menús, descargas,
//! `llama-server`) vive en `md`.

use std::collections::BTreeMap;
use std::path::Path;

/// Gigabyte en bytes (usado para convertir los tamaños aproximados de RAM).
pub const GIB: u64 = 1073741824;

// --- Categorías del menú (el orden es el orden en pantalla) ------------------
pub const CAT_CODE: &str = "Programación";
pub const CAT_THINK: &str = "Razonamiento / pensamiento";
pub const CAT_GEN: &str = "General y texto";
pub const CAT_LIGHT: &str = "Ligeros (poca RAM)";
pub const CAT_FIM: &str = "Autocompletado (FIM)";
pub const CAT_LOCAL: &str = "Otros descargados";

/// Categorías fijas en el orden en que se muestran (sin `Otros descargados`).
pub const CATEGORIES: &[&str] = &[CAT_CODE, CAT_THINK, CAT_GEN, CAT_LIGHT, CAT_FIM];

/// Modelo que el menú puede descargar solo (archivo exacto de Hugging Face).
///
/// Formato por línea: `Categoría|Etiqueta|repo|archivo.gguf|GB aprox.|nota`.
/// Para añadir uno nuevo basta con una línea más. El `doctor` comprueba que cada
/// archivo exista en Hugging Face.
#[derive(Debug, Clone, PartialEq)]
pub struct Preset {
    pub category: String,
    pub label: String,
    pub repo: String,
    pub file: String,
    pub size_gib: f64,
    pub note: String,
}

/// Líneas del catálogo (idénticas a las de `llm_menu.sh`).
const PRESET_LINES: &[&str] = &[
    // --- Programación (chat / edición / agentes) ---
    "Programación|Qwen2.5-Coder 7B Instruct Q4_K_M|bartowski/Qwen2.5-Coder-7B-Instruct-GGUF|Qwen2.5-Coder-7B-Instruct-Q4_K_M.gguf|4.7|el mejor equilibrio calidad/RAM",
    "Programación|DeepSeek-Coder 6.7B Instruct Q4_K_M|TheBloke/deepseek-coder-6.7B-instruct-GGUF|deepseek-coder-6.7b-instruct.Q4_K_M.gguf|4.1|clásico, 87 lenguajes",
    "Programación|Qwen2.5-Coder 3B Instruct Q4_K_M|bartowski/Qwen2.5-Coder-3B-Instruct-GGUF|Qwen2.5-Coder-3B-Instruct-Q4_K_M.gguf|1.9|rápido, tareas sencillas",
    "Programación|Qwen2.5-Coder 14B Instruct Q4_K_M|bartowski/Qwen2.5-Coder-14B-Instruct-GGUF|Qwen2.5-Coder-14B-Instruct-Q4_K_M.gguf|9.0|más listo, ~10 GB de RAM",
    "Programación|DeepSeek-Coder-V2-Lite 16B MoE Q4_K_M|bartowski/DeepSeek-Coder-V2-Lite-Instruct-GGUF|DeepSeek-Coder-V2-Lite-Instruct-Q4_K_M.gguf|10.4|MoE: rápido para su tamaño",
    "Programación|Qwen3-Coder 30B-A3B Q4_K_M|unsloth/Qwen3-Coder-30B-A3B-Instruct-GGUF|Qwen3-Coder-30B-A3B-Instruct-Q4_K_M.gguf|18.6|el más capaz; ~21 GB con contexto 16K",
    // --- Razonamiento / pensamiento ---
    "Razonamiento / pensamiento|Qwen3 8B Q4_K_M|unsloth/Qwen3-8B-GGUF|Qwen3-8B-Q4_K_M.gguf|5.0|razona + chat, muy versátil",
    "Razonamiento / pensamiento|DeepSeek-R1-Distill-Qwen 7B Q4_K_M|bartowski/DeepSeek-R1-Distill-Qwen-7B-GGUF|DeepSeek-R1-Distill-Qwen-7B-Q4_K_M.gguf|4.7|mates y lógica",
    "Razonamiento / pensamiento|Qwen3 14B Q4_K_M|unsloth/Qwen3-14B-GGUF|Qwen3-14B-Q4_K_M.gguf|9.0|razonamiento fuerte",
    "Razonamiento / pensamiento|DeepSeek-R1-Distill-Qwen 14B Q4_K_M|bartowski/DeepSeek-R1-Distill-Qwen-14B-GGUF|DeepSeek-R1-Distill-Qwen-14B-Q4_K_M.gguf|9.0|mates, lógica, análisis",
    "Razonamiento / pensamiento|Phi-4 14B Q4_K_M|bartowski/phi-4-GGUF|phi-4-Q4_K_M.gguf|9.1|muy bueno en STEM",
    "Razonamiento / pensamiento|gpt-oss 20B MXFP4|ggml-org/gpt-oss-20b-GGUF|gpt-oss-20b-mxfp4.gguf|12.1|MoE (3.6B activos), pesado en RAM",
    // --- General y texto ---
    "General y texto|Qwen2.5 7B Instruct Q4_K_M|bartowski/Qwen2.5-7B-Instruct-GGUF|Qwen2.5-7B-Instruct-Q4_K_M.gguf|4.7|buen español, multilingüe",
    "General y texto|Llama 3.1 8B Instruct Q4_K_M|bartowski/Meta-Llama-3.1-8B-Instruct-GGUF|Meta-Llama-3.1-8B-Instruct-Q4_K_M.gguf|4.9|generalista muy probado",
    "General y texto|Mistral 7B Instruct v0.3 Q4_K_M|bartowski/Mistral-7B-Instruct-v0.3-GGUF|Mistral-7B-Instruct-v0.3-Q4_K_M.gguf|4.4|redacción y resúmenes",
    "General y texto|Gemma 2 9B it Q4_K_M|bartowski/gemma-2-9b-it-GGUF|gemma-2-9b-it-Q4_K_M.gguf|5.8|texto muy natural",
    "General y texto|Gemma 3 12B it Q4_K_M|unsloth/gemma-3-12b-it-GGUF|gemma-3-12b-it-Q4_K_M.gguf|7.3|texto y multilingüe de calidad",
    "General y texto|Qwen2.5 14B Instruct Q4_K_M|bartowski/Qwen2.5-14B-Instruct-GGUF|Qwen2.5-14B-Instruct-Q4_K_M.gguf|9.0|generalista grande",
    // --- Ligeros (poca RAM) ---
    "Ligeros (poca RAM)|Qwen3 4B Instruct 2507 Q4_K_M|unsloth/Qwen3-4B-Instruct-2507-GGUF|Qwen3-4B-Instruct-2507-Q4_K_M.gguf|2.5|sorprendente para su tamaño",
    "Ligeros (poca RAM)|Gemma 3 4B it Q4_K_M|unsloth/gemma-3-4b-it-GGUF|gemma-3-4b-it-Q4_K_M.gguf|2.5|texto y multilingüe",
    "Ligeros (poca RAM)|Llama 3.2 3B Instruct Q4_K_M|bartowski/Llama-3.2-3B-Instruct-GGUF|Llama-3.2-3B-Instruct-Q4_K_M.gguf|2.0|rápido para tareas simples",
    "Ligeros (poca RAM)|Phi-3.5 mini 3.8B Q4_K_M|bartowski/Phi-3.5-mini-instruct-GGUF|Phi-3.5-mini-instruct-Q4_K_M.gguf|2.4|razona bien para ser pequeño",
    "Ligeros (poca RAM)|Llama 3.2 1B Instruct Q4_K_M|bartowski/Llama-3.2-1B-Instruct-GGUF|Llama-3.2-1B-Instruct-Q4_K_M.gguf|0.8|mínimo, solo tareas triviales",
    // --- Autocompletado (modelo base para :8081, NO son de chat) ---
    "Autocompletado (FIM)|Qwen2.5-Coder 1.5B Q8_0|ggml-org/Qwen2.5-Coder-1.5B-Q8_0-GGUF|qwen2.5-coder-1.5b-q8_0.gguf|1.7|recomendado: rápido y preciso",
    "Autocompletado (FIM)|Qwen2.5-Coder 0.5B Q8_0|ggml-org/Qwen2.5-Coder-0.5B-Q8_0-GGUF|qwen2.5-coder-0.5b-q8_0.gguf|0.7|ultraligero",
    "Autocompletado (FIM)|Qwen2.5-Coder 3B Q8_0|ggml-org/Qwen2.5-Coder-3B-Q8_0-GGUF|qwen2.5-coder-3b-q8_0.gguf|3.3|más preciso, más lento",
];

/// Analiza una línea del catálogo (`Categoría|Etiqueta|repo|archivo|GB|nota`).
/// Devuelve `None` si la línea no tiene los seis campos o el tamaño no es un
/// número.
pub fn parse_preset(line: &str) -> Option<Preset> {
    let mut parts = line.splitn(6, '|');
    let category = parts.next()?.to_owned();
    let label = parts.next()?.to_owned();
    let repo = parts.next()?.to_owned();
    let file = parts.next()?.to_owned();
    let size_gib = parts.next()?.parse::<f64>().ok()?;
    let note = parts.next()?.to_owned();
    Some(Preset {
        category,
        label,
        repo,
        file,
        size_gib,
        note,
    })
}

/// Catálogo completo de modelos descargables (omite líneas mal formadas).
pub fn presets() -> Vec<Preset> {
    PRESET_LINES
        .iter()
        .filter_map(|line| parse_preset(line))
        .collect()
}

/// Nombre "amigable" de una referencia a `.gguf`: basename sin `.gguf` y sin el
/// prefijo `…-GGUF_` (el alias que `llama-server` publica como id de modelo).
pub fn friendly_name(reference: &str) -> String {
    let base = Path::new(reference)
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| reference.to_owned());
    match base.rfind("-GGUF_") {
        Some(index) => base[index + "-GGUF_".len()..].to_owned(),
        None => base,
    }
}

/// Etiqueta orientativa de agente (tool calling). Por familia de modelo, no
/// medida en el equipo. Vacío = no se sabe. Recibe el nombre del archivo.
pub fn agent_tag(name: &str) -> &'static str {
    match classify_agent_capability(name) {
        Some(false) => " · NO sirve de agente",
        Some(true) => " · agente ✔",
        None => "",
    }
}

/// Clasificación estructurada de soporte de agente (`tool calling`).
pub fn classify_agent_capability(name: &str) -> Option<bool> {
    let lower = name.to_lowercase();
    if lower.starts_with("qwen2.5-coder-7b-instruct")
        || lower.starts_with("deepseek-coder")
        || lower.starts_with("deepseek-r1-distill")
    {
        Some(false)
    } else if lower.starts_with("qwen3-")
        || lower.starts_with("gpt-oss-")
        || lower.starts_with("meta-llama-3.1-")
        || lower.starts_with("mistral-7b-instruct-v0.3")
        || lower.starts_with("qwen2.5-7b-instruct")
        || lower.starts_with("qwen2.5-14b-instruct")
    {
        Some(true)
    } else {
        None
    }
}

/// Filtro de categoría en el instalador/gestor de LLM.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiCategoryFilter {
    All,
    Downloaded,
    Category(String),
}

/// Modelo listo para mostrarse en el panel lateral izquierdo de LLM.
#[derive(Debug, Clone, PartialEq)]
pub struct AiCatalogItem {
    pub name: String,
    pub reference: String,
    pub file_name: String,
    pub category: String,
    pub note: String,
    pub size_bytes: u64,
    pub partial_bytes: u64,
    pub downloaded: bool,
    pub is_fim: bool,
    pub agent_capable: Option<bool>,
    pub heavy_for_ram: bool,
}

/// Filtra y ordena modelos (descargados primero, luego por relevancia/orden).
pub fn filter_ai_catalog(
    items: &[AiCatalogItem],
    filter: &AiCategoryFilter,
    query: &str,
) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    let has_query = !q.is_empty();

    let mut hits: Vec<(u8, u8, usize)> = Vec::new();
    for (idx, item) in items.iter().enumerate() {
        let cat_ok = match filter {
            AiCategoryFilter::All => true,
            AiCategoryFilter::Downloaded => item.downloaded,
            AiCategoryFilter::Category(cat) => &item.category == cat,
        };
        if !cat_ok {
            continue;
        }
        let relevance = if !has_query {
            0
        } else {
            let best = crate::fuzzy::score(&q, &item.name)
                .or_else(|| item.name.to_lowercase().contains(&q).then_some(2))
                .or_else(|| item.note.to_lowercase().contains(&q).then_some(3))
                .or_else(|| item.category.to_lowercase().contains(&q).then_some(4))
                .or_else(|| item.file_name.to_lowercase().contains(&q).then_some(5));
            match best {
                Some(score) => score,
                None => continue,
            }
        };
        let dl_group = if item.downloaded { 0u8 } else { 1u8 };
        hits.push((dl_group, relevance, idx));
    }

    hits.sort_unstable();
    hits.into_iter().map(|(_, _, idx)| idx).collect()
}

/// Geometría adaptativa concéntrica para el panel izquierdo del instalador LLM.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AiPanelMetrics {
    pub outer_border: f32,
    pub inner_border: f32,
    pub control_border: f32,
    pub frame_gap: f32,
    pub inner_pad: f32,
    pub card_pad: f32,
    pub section_gap: f32,
    pub card_gap: f32,
    pub left_margin: f32,
    pub top_margin: f32,
    pub radius_outer: f32,
    pub radius_inner: f32,
    pub radius_control: f32,
    pub radius_badge: f32,
    pub window_width: f32,
    pub window_height: f32,
    pub status_height: f32,
    pub slots_height: f32,
    pub filter_height: f32,
    pub card_height: f32,
    pub footer_height: f32,
    pub font_size_title: f32,
    pub font_size_normal: f32,
    pub font_size_small: f32,
    pub visible_cards: usize,
}

impl AiPanelMetrics {
    /// Deriva medidas amplias, legibles y concéntricas según el monitor lógico.
    pub fn from_screen(screen_w: f32, screen_h: f32) -> Self {
        let w = screen_w.max(480.0);
        let h = screen_h.max(480.0);

        let outer_border = 1.0_f32;
        let inner_border = 1.0_f32;
        let control_border = 1.0_f32;

        let frame_gap = (h * 0.0046).round().clamp(4.0, 10.0);
        let inner_pad = (h * 0.0083).round().clamp(6.0, 18.0);
        let card_pad = (h * 0.0046).round().clamp(4.0, 12.0);
        let section_gap = (h * 0.0074).round().clamp(6.0, 14.0);
        let card_gap = (h * 0.0055).round().clamp(4.0, 10.0);

        let left_margin = (h * 0.011).round().clamp(8.0, 24.0);
        let top_margin = (h * 0.035).round().clamp(16.0, 64.0);

        let radius_outer = (h * 0.0222).round().clamp(18.0, 42.0);
        let radius_inner = (radius_outer - frame_gap - outer_border).max(0.0);
        let radius_control = (radius_inner - inner_pad - inner_border).max(0.0);
        let radius_badge = (radius_control - card_pad - control_border).max(0.0);

        let window_width = (w * 0.33).round().clamp(420.0, 740.0).min(w * 0.90);
        let status_height = (h * 0.068).round().clamp(58.0, 104.0);
        let slots_height = (h * 0.068).round().clamp(58.0, 104.0);
        let filter_height = (h * 0.066).round().clamp(56.0, 100.0);
        let card_height = (h * 0.058).round().clamp(50.0, 90.0);
        let footer_height = (h * 0.022).round().clamp(18.0, 36.0);
        let font_size_title = (h * 0.0145).round().clamp(13.0, 24.0);
        let font_size_normal = (h * 0.013).round().clamp(12.0, 21.0);
        let font_size_small = (h * 0.0111).round().clamp(10.5, 18.0);

        let chrome_y = 2.0 * (frame_gap + outer_border + inner_pad + inner_border);
        let max_panel_h = (h - top_margin - 64.0).max(380.0);
        let fixed_h = chrome_y
            + status_height
            + slots_height
            + filter_height
            + footer_height
            + section_gap * 4.0;
        let avail_list_h = (max_panel_h - fixed_h).max(card_height * 3.0);
        let visible_cards =
            (((avail_list_h + card_gap) / (card_height + card_gap)).floor() as usize).clamp(3, 7);

        let list_h = (visible_cards as f32) * card_height
            + (visible_cards.saturating_sub(1) as f32) * card_gap;
        let window_height = (fixed_h + list_h).round();

        Self {
            outer_border,
            inner_border,
            control_border,
            frame_gap,
            inner_pad,
            card_pad,
            section_gap,
            card_gap,
            left_margin,
            top_margin,
            radius_outer,
            radius_inner,
            radius_control,
            radius_badge,
            window_width,
            window_height,
            status_height,
            slots_height,
            filter_height,
            card_height,
            footer_height,
            font_size_title,
            font_size_normal,
            font_size_small,
            visible_cards,
        }
    }
}

/// Formatea bytes en gibibytes con un decimal (como `awk '%.1f'`).
pub fn gib(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / GIB as f64)
}

/// Aviso de RAM: un modelo que ocupa más del ~65 % de la RAM total del equipo
/// acaba en swap. Devuelve el sufijo a añadir a la etiqueta (o vacío).
pub fn ram_warn(bytes: u64, total_bytes: u64) -> &'static str {
    if bytes > total_bytes.saturating_mul(65) / 100 {
        " ⚠ pesado para tu RAM"
    } else {
        ""
    }
}

// --- Referencias `dl:repo/archivo.gguf` --------------------------------------

/// Archivo (solo el nombre) de una referencia `dl:repo/archivo.gguf`.
pub fn dl_file(reference: &str) -> String {
    let rest = reference.strip_prefix("dl:").unwrap_or(reference);
    Path::new(rest)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| rest.to_owned())
}

/// Repositorio (`repo`) de una referencia `dl:repo/archivo.gguf`.
pub fn dl_repo(reference: &str) -> String {
    let rest = reference.strip_prefix("dl:").unwrap_or(reference);
    Path::new(rest)
        .parent()
        .map(|parent| parent.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Bytes aproximados de una referencia `dl:…` según el catálogo (`0` si no está).
pub fn preset_bytes(reference: &str) -> u64 {
    for preset in presets() {
        let candidate = format!("dl:{}/{}", preset.repo, preset.file);
        if candidate == reference {
            return (preset.size_gib * GIB as f64) as u64;
        }
    }
    0
}

/// Clave de traducción (`escritorio.ai_nota_*`) para la descripción de un modelo del catálogo.
pub fn preset_note_key(file: &str) -> Option<&'static str> {
    match file {
        "Qwen2.5-Coder-7B-Instruct-Q4_K_M.gguf" => Some("escritorio.ai_nota_qwen25_coder_7b"),
        "deepseek-coder-6.7b-instruct.Q4_K_M.gguf" => Some("escritorio.ai_nota_deepseek_coder_67b"),
        "Qwen2.5-Coder-3B-Instruct-Q4_K_M.gguf" => Some("escritorio.ai_nota_qwen25_coder_3b"),
        "Qwen2.5-Coder-14B-Instruct-Q4_K_M.gguf" => Some("escritorio.ai_nota_qwen25_coder_14b"),
        "DeepSeek-Coder-V2-Lite-Instruct-Q4_K_M.gguf" => {
            Some("escritorio.ai_nota_deepseek_coder_v2_lite")
        }
        "Qwen3-Coder-30B-A3B-Instruct-Q4_K_M.gguf" => Some("escritorio.ai_nota_qwen3_coder_30b"),
        "Qwen3-8B-Q4_K_M.gguf" => Some("escritorio.ai_nota_qwen3_8b"),
        "DeepSeek-R1-Distill-Qwen-7B-Q4_K_M.gguf" => Some("escritorio.ai_nota_deepseek_r1_7b"),
        "Qwen3-14B-Q4_K_M.gguf" => Some("escritorio.ai_nota_qwen3_14b"),
        "DeepSeek-R1-Distill-Qwen-14B-Q4_K_M.gguf" => Some("escritorio.ai_nota_deepseek_r1_14b"),
        "phi-4-Q4_K_M.gguf" => Some("escritorio.ai_nota_phi4_14b"),
        "gpt-oss-20b-mxfp4.gguf" => Some("escritorio.ai_nota_gpt_oss_20b"),
        "Qwen2.5-7B-Instruct-Q4_K_M.gguf" => Some("escritorio.ai_nota_qwen25_7b"),
        "Meta-Llama-3.1-8B-Instruct-Q4_K_M.gguf" => Some("escritorio.ai_nota_llama31_8b"),
        "Mistral-7B-Instruct-v0.3-Q4_K_M.gguf" => Some("escritorio.ai_nota_mistral_7b"),
        "gemma-2-9b-it-Q4_K_M.gguf" => Some("escritorio.ai_nota_gemma2_9b"),
        "gemma-3-12b-it-Q4_K_M.gguf" => Some("escritorio.ai_nota_gemma3_12b"),
        "Qwen2.5-14B-Instruct-Q4_K_M.gguf" => Some("escritorio.ai_nota_qwen25_14b"),
        "Qwen3-4B-Instruct-2507-Q4_K_M.gguf" => Some("escritorio.ai_nota_qwen3_4b"),
        "gemma-3-4b-it-Q4_K_M.gguf" => Some("escritorio.ai_nota_gemma3_4b"),
        "Llama-3.2-3B-Instruct-Q4_K_M.gguf" => Some("escritorio.ai_nota_llama32_3b"),
        "Phi-3.5-mini-instruct-Q4_K_M.gguf" => Some("escritorio.ai_nota_phi35_mini"),
        "Llama-3.2-1B-Instruct-Q4_K_M.gguf" => Some("escritorio.ai_nota_llama32_1b"),
        "qwen2.5-coder-1.5b-q8_0.gguf" => Some("escritorio.ai_nota_qwen25_coder_15b_fim"),
        "qwen2.5-coder-0.5b-q8_0.gguf" => Some("escritorio.ai_nota_qwen25_coder_05b_fim"),
        "qwen2.5-coder-3b-q8_0.gguf" => Some("escritorio.ai_nota_qwen25_coder_3b_fim"),
        _ => None,
    }
}

// --- `models.env` (configuración compartida con el módulo de IA) -------------

/// Configuración de IA ya resuelta (`models.env` + valores por defecto).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelsEnv {
    pub chat_model: String,
    pub chat_port: u16,
    pub chat_ctx: u32,
    pub threads: u32,
    pub fim_model: String,
    pub fim_port: u16,
    pub fim_ctx: u32,
    pub fim_threads: u32,
    /// Capas a la GPU: `"0"` = solo CPU; `""` = que decida llama.cpp.
    pub ngl: String,
}

impl Default for ModelsEnv {
    fn default() -> Self {
        Self {
            chat_model: String::new(),
            chat_port: 8080,
            chat_ctx: 16384,
            threads: 6,
            fim_model: String::new(),
            fim_port: 8081,
            fim_ctx: 4096,
            fim_threads: 2,
            ngl: "0".to_owned(),
        }
    }
}

/// Expande `$NOMBRE` y `${NOMBRE}` en `text` con los valores de `get`. Las
/// variables sin definir quedan tal cual.
pub fn expand_env_vars(text: &str, get: &impl Fn(&str) -> Option<String>) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'$' && i + 1 < bytes.len() {
            if bytes[i + 1] == b'{' {
                // ${NOMBRE}
                if let Some(end) = text[i + 2..].find('}') {
                    let name = &text[i + 2..i + 2 + end];
                    if let Some(value) = get(name) {
                        out.push_str(&value);
                    } else {
                        out.push_str(&text[i..i + 2 + end + 1]);
                    }
                    i += 2 + end + 1;
                    continue;
                }
            } else {
                // $NOMBRE (letras, dígitos y guion bajo)
                let start = i + 1;
                let mut end = start;
                while end < bytes.len()
                    && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_')
                {
                    end += 1;
                }
                if end > start {
                    let name = &text[start..end];
                    if let Some(value) = get(name) {
                        out.push_str(&value);
                    } else {
                        out.push_str(&text[i..end]);
                    }
                    i = end;
                    continue;
                }
            }
        }
        let ch = text[i..].chars().next().unwrap_or('\u{fffd}');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Quita las comillas dobles o simples que rodean un valor de `models.env`.
fn strip_quotes(value: &str) -> &str {
    let value = value.trim();
    if value.len() >= 2 {
        let first = value.as_bytes()[0];
        let last = value.as_bytes()[value.len() - 1];
        if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
            return &value[1..value.len() - 1];
        }
    }
    value
}

/// Analiza un `models.env` (sintaxis bash `CLAVE=valor`, comentarios con `#`,
/// comillas opcionales) y devuelve la configuración con variables expandidas y
/// valores por defecto. Las claves desconocidas se ignoran.
pub fn parse_models_env(text: &str, get: &impl Fn(&str) -> Option<String>) -> ModelsEnv {
    let mut vars: BTreeMap<String, String> = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = strip_quotes(value);
        vars.insert(key.trim().to_owned(), expand_env_vars(value, get));
    }

    let get_int = |name: &str| vars.get(name).and_then(|value| value.parse::<u32>().ok());
    let get_port = |name: &str| vars.get(name).and_then(|value| value.parse::<u16>().ok());

    ModelsEnv {
        chat_model: vars.get("CHAT_MODEL").cloned().unwrap_or_default(),
        chat_port: get_port("CHAT_PORT").unwrap_or(8080),
        chat_ctx: get_int("CHAT_CTX").unwrap_or(16384),
        threads: get_int("THREADS").unwrap_or(6),
        fim_model: vars.get("FIM_MODEL").cloned().unwrap_or_default(),
        fim_port: get_port("FIM_PORT").unwrap_or(8081),
        fim_ctx: get_int("FIM_CTX").unwrap_or(4096),
        fim_threads: get_int("FIM_THREADS").unwrap_or(2),
        ngl: vars.get("NGL").cloned().unwrap_or_else(|| "0".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_every_shipped_preset() {
        let parsed = presets();
        assert_eq!(parsed.len(), PRESET_LINES.len());
        for preset in &parsed {
            assert!(!preset.category.is_empty());
            assert!(!preset.label.is_empty());
            assert!(!preset.repo.is_empty());
            assert!(!preset.file.is_empty());
            assert!(preset.size_gib > 0.0);
            assert!(!preset.note.is_empty());
        }
    }

    #[test]
    fn friendly_name_strips_extension_and_gguf_prefix() {
        assert_eq!(
            friendly_name("/ruta/Qwen2.5-Coder-7B-Instruct-Q4_K_M.gguf"),
            "Qwen2.5-Coder-7B-Instruct-Q4_K_M"
        );
        assert_eq!(friendly_name("algo-GGUF_Base-Q4_0.gguf"), "Base-Q4_0");
        assert_eq!(friendly_name("sin_extension"), "sin_extension");
    }

    #[test]
    fn agent_tag_classifies_families() {
        assert_eq!(
            agent_tag("Qwen2.5-Coder-7B-Instruct-Q4_K_M.gguf"),
            " · NO sirve de agente"
        );
        assert_eq!(
            agent_tag("deepseek-r1-distill-qwen-7b.gguf"),
            " · NO sirve de agente"
        );
        assert_eq!(agent_tag("Qwen3-8B-Q4_K_M.gguf"), " · agente ✔");
        assert_eq!(
            agent_tag("Meta-Llama-3.1-8B-Instruct-Q4_K_M.gguf"),
            " · agente ✔"
        );
        assert_eq!(
            agent_tag("mistral-7b-instruct-v0.3-Q4_K_M.gguf"),
            " · agente ✔"
        );
        assert_eq!(agent_tag("modelo-desconocido.gguf"), "");
    }

    #[test]
    fn gib_formats_one_decimal() {
        assert_eq!(gib(GIB), "1.0");
        assert_eq!(gib(5046586572), "4.7");
        assert_eq!(gib(0), "0.0");
    }

    #[test]
    fn ram_warn_triggers_above_65_percent() {
        assert_eq!(ram_warn(7 * GIB, 10 * GIB), " ⚠ pesado para tu RAM");
        assert_eq!(ram_warn(6 * GIB, 10 * GIB), "");
    }

    #[test]
    fn dl_ref_helpers_split_repo_and_file() {
        let reference = "dl:unsloth/Qwen3-8B-GGUF/Qwen3-8B-Q4_K_M.gguf";
        assert_eq!(dl_file(reference), "Qwen3-8B-Q4_K_M.gguf");
        assert_eq!(dl_repo(reference), "unsloth/Qwen3-8B-GGUF");
    }

    #[test]
    fn preset_bytes_looks_up_the_catalog() {
        let reference = "dl:unsloth/Qwen3-8B-GGUF/Qwen3-8B-Q4_K_M.gguf";
        assert_eq!(preset_bytes(reference), (5.0 * GIB as f64) as u64);
        assert_eq!(preset_bytes("dl:no/existe.gguf"), 0);
    }

    #[test]
    fn expand_env_vars_handles_home_and_braces() {
        let get = |name: &str| match name {
            "HOME" => Some("/home/ana".to_owned()),
            "XDG" => Some("/xdg".to_owned()),
            _ => None,
        };
        assert_eq!(
            expand_env_vars("$HOME/models/a.gguf", &get),
            "/home/ana/models/a.gguf"
        );
        assert_eq!(expand_env_vars("${XDG}/ai", &get), "/xdg/ai");
        // Variable sin definir: queda tal cual.
        assert_eq!(expand_env_vars("$NOPE/x", &get), "$NOPE/x");
        // Texto sin variables: intacto.
        assert_eq!(expand_env_vars("hola", &get), "hola");
    }

    #[test]
    fn parse_models_env_applies_defaults_and_overrides() {
        let get = |name: &str| match name {
            "HOME" => Some("/home/ana".to_owned()),
            _ => None,
        };
        let text = "\
# comentario
CHAT_MODEL=\"$HOME/models/chat.gguf\"
CHAT_PORT=9090
FIM_MODEL='/home/ana/models/fim.gguf'
";
        let env = parse_models_env(text, &get);
        assert_eq!(env.chat_model, "/home/ana/models/chat.gguf");
        assert_eq!(env.chat_port, 9090);
        assert_eq!(env.fim_model, "/home/ana/models/fim.gguf");
        // Sin definir: valores por defecto.
        assert_eq!(env.chat_ctx, 16384);
        assert_eq!(env.threads, 6);
        assert_eq!(env.fim_port, 8081);
        assert_eq!(env.fim_ctx, 4096);
        assert_eq!(env.fim_threads, 2);
        assert_eq!(env.ngl, "0");
    }

    #[test]
    fn parse_models_env_ignores_bad_lines_and_values() {
        let get = |_: &str| None;
        let text = "esto no es una asignacion\nCHAT_CTX=no-numero\nCHAT_PORT=999999\n";
        let env = parse_models_env(text, &get);
        // Los valores inválidos caen a los valores por defecto.
        assert_eq!(env.chat_ctx, 16384);
        assert_eq!(env.chat_port, 8080);
    }

    #[test]
    fn classifies_agent_and_filters_catalog_downloaded_first() {
        assert_eq!(
            classify_agent_capability("Qwen3-8B-Q4_K_M.gguf"),
            Some(true)
        );
        assert_eq!(
            classify_agent_capability("Qwen2.5-Coder-7B-Instruct-Q4_K_M.gguf"),
            Some(false)
        );
        assert_eq!(classify_agent_capability("otro.gguf"), None);

        let items = vec![
            AiCatalogItem {
                name: "Qwen3 8B".to_owned(),
                reference: "dl:a/b.gguf".to_owned(),
                file_name: "b.gguf".to_owned(),
                category: CAT_THINK.to_owned(),
                note: "razona".to_owned(),
                size_bytes: 5 * GIB,
                partial_bytes: 0,
                downloaded: false,
                is_fim: false,
                agent_capable: Some(true),
                heavy_for_ram: false,
            },
            AiCatalogItem {
                name: "Qwen2.5-Coder 1.5B".to_owned(),
                reference: "/models/fim.gguf".to_owned(),
                file_name: "fim.gguf".to_owned(),
                category: CAT_FIM.to_owned(),
                note: "rapido".to_owned(),
                size_bytes: 2 * GIB,
                partial_bytes: 0,
                downloaded: true,
                is_fim: true,
                agent_capable: None,
                heavy_for_ram: false,
            },
        ];

        assert_eq!(
            filter_ai_catalog(&items, &AiCategoryFilter::All, ""),
            vec![1, 0]
        );
        assert_eq!(
            filter_ai_catalog(&items, &AiCategoryFilter::Downloaded, ""),
            vec![1]
        );
        assert_eq!(
            filter_ai_catalog(
                &items,
                &AiCategoryFilter::Category(CAT_THINK.to_owned()),
                "razona"
            ),
            vec![0]
        );
    }

    #[test]
    fn ai_panel_metrics_are_concentric_and_readable() {
        for (w, h) in [
            (1024.0, 768.0),
            (1366.0, 768.0),
            (1920.0, 1080.0),
            (2560.0, 1440.0),
            (3840.0, 2160.0),
        ] {
            let m = AiPanelMetrics::from_screen(w, h);
            assert!(
                (m.radius_inner - (m.radius_outer - m.frame_gap - m.outer_border).max(0.0)).abs()
                    < f32::EPSILON
            );
            assert!(
                (m.radius_control - (m.radius_inner - m.inner_pad - m.inner_border).max(0.0)).abs()
                    < f32::EPSILON
            );
            assert!(
                (m.radius_badge - (m.radius_control - m.card_pad - m.control_border).max(0.0))
                    .abs()
                    < f32::EPSILON
            );
            assert!(m.window_width <= w * 0.90);
            assert!(m.font_size_small >= 10.5);
        }
    }

    #[test]
    fn every_preset_has_unique_i18n_note_key_in_reference_catalog() -> Result<(), String> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../lang/es.toml");
        let catalog = crate::language::Catalog::load(&path)
            .map_err(|err| format!("no se pudo cargar es.toml: {err}"))?;
        let mut seen = std::collections::BTreeSet::new();

        for preset in presets() {
            let full_key = preset_note_key(&preset.file)
                .ok_or_else(|| format!("falta clave i18n para {}", preset.file))?;
            if !seen.insert(full_key) {
                return Err(format!("clave i18n duplicada: {full_key}"));
            }
            let (section, name) = full_key
                .split_once('.')
                .ok_or_else(|| format!("clave i18n sin sección: {full_key}"))?;
            if catalog.get(section, name).is_none() {
                return Err(format!("clave ausente en es.toml: {full_key}"));
            }
        }
        Ok(())
    }
}
