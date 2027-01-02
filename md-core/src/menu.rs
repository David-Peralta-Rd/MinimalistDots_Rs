//! Lógica de filtrado compartido para menús genéricos y heredados.
//!
//! El parseo del protocolo `dmenu`/`cliphist` vive en `dmenu.rs` y la lógica
//! del lanzador de aplicaciones (`Super + A`) vive en `launcher.rs`.

use crate::fuzzy::score;

/// Una entrada de menú en su forma de datos. `icon` es una ruta o un nombre de
/// icono (texto); convertirlo a imagen es responsabilidad de la capa de UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuEntry {
    pub label: String,
    pub icon: String,
    pub extra: String,
}

impl MenuEntry {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            icon: String::new(),
            extra: String::new(),
        }
    }
}

/// Cómo filtra y ordena un menú.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuMode {
    /// `dmenu`: respeta el orden original y solo filtra por etiqueta.
    Dmenu,
    /// Lanzador: ordena por relevancia (etiqueta y, como respaldo, `extra`).
    Launcher,
}

/// Filtra y ordena `entries` según `query`, devolviendo los índices en el orden
/// en que deben mostrarse.
pub fn filter(entries: &[MenuEntry], query: &str, mode: MenuMode) -> Vec<usize> {
    let query = query.trim();
    if query.is_empty() {
        let mut indices: Vec<usize> = (0..entries.len()).collect();
        if mode == MenuMode::Launcher {
            // El lanzador siempre muestra alfabéticamente cuando no hay búsqueda.
            indices.sort_by(|&a, &b| {
                entries[a]
                    .label
                    .to_lowercase()
                    .cmp(&entries[b].label.to_lowercase())
                    .then(a.cmp(&b))
            });
        }
        return indices;
    }

    let query = query.to_lowercase();
    match mode {
        MenuMode::Dmenu => (0..entries.len())
            .filter(|&index| score(&query, &entries[index].label).is_some())
            .collect(),
        MenuMode::Launcher => {
            let mut hits: Vec<(u8, usize)> = Vec::new();
            for (index, entry) in entries.iter().enumerate() {
                let relevance = match score(&query, &entry.label) {
                    Some(value) => Some(value),
                    None => {
                        if entry.extra.is_empty() {
                            None
                        } else {
                            // La coincidencia por `extra` (p. ej. el nombre genérico)
                            // puntúa por debajo de cualquier coincidencia de etiqueta.
                            score(&query, &entry.extra).map(|value| value.saturating_add(4))
                        }
                    }
                };
                if let Some(value) = relevance {
                    hits.push((value, index));
                }
            }
            // (relevancia, índice original): empates resueltos por orden original.
            hits.sort_unstable();
            hits.into_iter().map(|(_, index)| index).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(label: &str, icon: &str, extra: &str) -> MenuEntry {
        MenuEntry {
            label: label.to_owned(),
            icon: icon.to_owned(),
            extra: extra.to_owned(),
        }
    }

    #[test]
    fn dmenu_preserves_order_and_filters_by_label() {
        let entries = vec![
            entry("firefox", "", ""),
            entry("terminal", "", ""),
            entry("editor", "", ""),
        ];
        assert_eq!(filter(&entries, "t", MenuMode::Dmenu), vec![1, 2]);
        assert_eq!(filter(&entries, "", MenuMode::Dmenu), vec![0, 1, 2]);
    }

    #[test]
    fn launcher_ranks_by_relevance() {
        let entries = vec![
            entry("mi terminal", "", ""),
            entry("Terminal", "", ""),
            entry("intercambio", "", ""),
            entry("editor", "", "Editor de texto"),
        ];
        // "ter" empieza en "Terminal" (0), luego palabra en "mi terminal" (1),
        // luego contiene en "intercambio" (2).
        assert_eq!(filter(&entries, "ter", MenuMode::Launcher), vec![1, 0, 2]);
    }

    #[test]
    fn launcher_falls_back_to_extra() {
        let entries = vec![
            entry("código", "", ""),
            entry("navegador", "", "editor de texto"),
        ];
        // "editor" no coincide con etiquetas; cae al `extra` de "navegador".
        assert_eq!(filter(&entries, "editor", MenuMode::Launcher), vec![1]);
    }

    #[test]
    fn launcher_sorts_alphabetically_without_query() {
        let entries = vec![
            entry("zeta", "", ""),
            entry("alfa", "", ""),
            entry("medio", "", ""),
        ];
        assert_eq!(filter(&entries, "", MenuMode::Launcher), vec![1, 2, 0]);
    }
}
