//! Historial de `cliphist`: parseo de las líneas de `cliphist list`.

/// Una entrada del historial.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipEntry {
    /// Línea completa (`id<TAB>preview`): se devuelve a `cliphist decode`/`delete`.
    pub line: String,
    /// Texto visible (`preview`, sin el id).
    pub preview: String,
}

/// Parsea una línea de `cliphist list` ("id<TAB>preview").
///
/// El `preview` puede contener tabuladores; solo se separa el primer campo.
pub fn parse_clip_line(line: &str) -> ClipEntry {
    let preview = line.split_once('\t').map_or(line, |(_, preview)| preview);
    ClipEntry {
        line: line.to_owned(),
        preview: preview.to_owned(),
    }
}

/// Parsea la salida completa de `cliphist list` (ignora líneas vacías).
pub fn parse_clip_list(output: &str) -> Vec<ClipEntry> {
    output
        .lines()
        .filter(|line| !line.is_empty())
        .map(parse_clip_line)
        .collect()
}

/// Tipo de contenido de una entrada de `cliphist`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipKind {
    Text,
    Image,
}

/// Filtro activo en el panel de portapapeles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipFilter {
    All,
    Text,
    Image,
}

impl ClipFilter {
    pub fn next(self) -> Self {
        match self {
            Self::All => Self::Text,
            Self::Text => Self::Image,
            Self::Image => Self::All,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            Self::All => Self::Image,
            Self::Text => Self::All,
            Self::Image => Self::Text,
        }
    }
}

/// Entrada clasificada y formateada lista para la UI de portapapeles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipItem {
    pub id: String,
    pub line: String,
    pub preview: String,
    pub meta: String,
    pub kind: ClipKind,
}

/// Clasifica una entrada de `cliphist` entre texto e imagen binaria.
pub fn classify_clip_entry(entry: &ClipEntry) -> ClipItem {
    let id = entry
        .line
        .split_once('\t')
        .map(|(raw_id, _)| raw_id.trim())
        .unwrap_or("")
        .to_owned();
    let trimmed = entry.preview.trim();

    if let Some(inner) = trimmed
        .strip_prefix("[[ binary data ")
        .and_then(|s| s.strip_suffix("]]"))
    {
        let meta = if id.is_empty() {
            "IMG".to_owned()
        } else {
            format!("#{id}")
        };
        return ClipItem {
            id,
            line: entry.line.clone(),
            preview: inner.trim().to_owned(),
            meta,
            kind: ClipKind::Image,
        };
    }

    let char_count = entry.preview.chars().count();
    let collapsed = entry
        .preview
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let mut chars = collapsed.chars();
    let short: String = chars.by_ref().take(92).collect();
    let preview = if chars.next().is_some() {
        format!("{short}…")
    } else {
        short
    };
    let id_label = if id.is_empty() { "-" } else { id.as_str() };
    let meta = format!("#{id_label} · {char_count} chars");

    ClipItem {
        id,
        line: entry.line.clone(),
        preview,
        meta,
        kind: ClipKind::Text,
    }
}

/// Filtra entradas por tipo y búsqueda difusa preservando recencia.
pub fn filter_clip_items(items: &[ClipItem], filter: ClipFilter, query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    let has_query = !q.is_empty();

    let mut matched: Vec<(u8, usize)> = Vec::new();
    for (idx, item) in items.iter().enumerate() {
        let kind_ok = match filter {
            ClipFilter::All => true,
            ClipFilter::Text => item.kind == ClipKind::Text,
            ClipFilter::Image => item.kind == ClipKind::Image,
        };
        if !kind_ok {
            continue;
        }
        if !has_query {
            matched.push((0, idx));
            continue;
        }
        let rank = crate::fuzzy::score(&q, &item.preview).or_else(|| {
            item.preview
                .to_lowercase()
                .contains(&q)
                .then_some(2u8)
                .or_else(|| item.id.contains(&q).then_some(1u8))
        });
        if let Some(score) = rank {
            matched.push((score, idx));
        }
    }

    if has_query {
        matched.sort_unstable();
    }
    matched.into_iter().map(|(_, idx)| idx).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_id_from_preview() {
        let entry = parse_clip_line("42\tHello world");
        assert_eq!(entry.line, "42\tHello world");
        assert_eq!(entry.preview, "Hello world");
    }

    #[test]
    fn keeps_line_without_tab() {
        let entry = parse_clip_line("sin tab");
        assert_eq!(entry.line, "sin tab");
        assert_eq!(entry.preview, "sin tab");
    }

    #[test]
    fn preview_may_contain_tabs() {
        let entry = parse_clip_line("7\ta\tb");
        assert_eq!(entry.preview, "a\tb");
    }

    #[test]
    fn parses_list_and_ignores_empty_lines() {
        let entries = parse_clip_list("1\ta\n2\tb\n\n");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[1].preview, "b");
    }

    #[test]
    fn classifies_text_and_binary_image_entries() {
        let text = classify_clip_entry(&parse_clip_line("42\thola\nmundo\tprueba"));
        assert_eq!(text.kind, ClipKind::Text);
        assert_eq!(text.id, "42");
        assert_eq!(text.preview, "hola mundo prueba");
        assert!(text.meta.starts_with("#42"));

        let img = classify_clip_entry(&parse_clip_line("99\t[[ binary data 48 KiB png 800x600 ]]"));
        assert_eq!(img.kind, ClipKind::Image);
        assert_eq!(img.id, "99");
        assert_eq!(img.preview, "48 KiB png 800x600");
        assert_eq!(img.meta, "#99");
    }

    #[test]
    fn filters_clip_items_by_kind_and_query() {
        let items = vec![
            classify_clip_entry(&parse_clip_line("1\tcargo build")),
            classify_clip_entry(&parse_clip_line("2\t[[ binary data 12 KiB png 10x10 ]]")),
            classify_clip_entry(&parse_clip_line("3\thola mundo")),
        ];
        assert_eq!(
            filter_clip_items(&items, ClipFilter::All, ""),
            vec![0, 1, 2]
        );
        assert_eq!(filter_clip_items(&items, ClipFilter::Text, ""), vec![0, 2]);
        assert_eq!(filter_clip_items(&items, ClipFilter::Image, ""), vec![1]);
        assert_eq!(filter_clip_items(&items, ClipFilter::All, "cargo"), vec![0]);
        assert_eq!(ClipFilter::All.next().next(), ClipFilter::Image);
    }
}
