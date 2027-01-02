//! Protocolo de texto de `dmenu` / `cliphist`.
//!
//! Solo parseo puro de líneas: aquí no hay ranking de lanzador ni UI.

use crate::menu::MenuEntry;

/// Separa una línea de `dmenu` en `(etiqueta, icono)`.
///
/// - Normal: el separador de miniatura es TAB (`etiqueta<TAB>ruta`).
/// - Raw: la línea entera es la etiqueta; opcionalmente puede llevar una
///   miniatura tras `\x1f` (`línea\x1fruta`), como hace `cliphist`.
pub fn parse_dmenu_line(line: &str, raw: bool) -> MenuEntry {
    let separator = if raw { '\x1f' } else { '\t' };
    match line.split_once(separator) {
        Some((label, icon)) => MenuEntry {
            label: label.to_owned(),
            icon: icon.to_owned(),
            extra: String::new(),
        },
        None => MenuEntry::new(line),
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
    fn parses_plain_line() {
        assert_eq!(parse_dmenu_line("hola", false), MenuEntry::new("hola"));
    }

    #[test]
    fn parses_tab_separator() {
        assert_eq!(
            parse_dmenu_line("hola\t/ruta/img.png", false),
            entry("hola", "/ruta/img.png", "")
        );
    }

    #[test]
    fn parses_raw_with_unit_separator() {
        assert_eq!(
            parse_dmenu_line("línea completa\x1f/ruta/img.png", true),
            entry("línea completa", "/ruta/img.png", "")
        );
        // En raw sin separador, toda la línea es la etiqueta.
        assert_eq!(
            parse_dmenu_line("línea completa", true),
            MenuEntry::new("línea completa")
        );
    }
}
