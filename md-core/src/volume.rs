//! Estado del volumen y utilidades puras (sin ejecutar `wpctl`).

/// Nivel de volumen (0–100) y si está silenciado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VolumeState {
    pub muted: bool,
    pub level: u8,
}

impl VolumeState {
    /// Parsea la salida de `wpctl get-volume @DEFAULT_AUDIO_SINK@`.
    ///
    /// Formato esperado: `Volume: 0.70` o `Volume: 0.70 [MUTED]`. El nivel se
    /// redondea a 0–100; `None` si no se reconoce la salida.
    pub fn parse_wpctl(output: &str) -> Option<Self> {
        let muted = output.contains("[MUTED]");
        let level = output
            .split_whitespace()
            .find_map(|token| token.parse::<f32>().ok())
            .map(|value| ((value * 100.0).round() as u8).min(100))?;
        Some(Self { muted, level })
    }

    /// Icono (nerd-font) que representa el estado de salida.
    pub fn icon(&self) -> &'static str {
        if self.muted {
            "󰝟"
        } else if self.level >= 70 {
            "󰕾"
        } else if self.level >= 30 {
            "󰖀"
        } else {
            "󰕿"
        }
    }

    /// Icono (nerd-font) que representa el estado del micrófono.
    pub fn mic_icon(&self) -> &'static str {
        if self.muted { "󰍭" } else { "󰍬" }
    }

    /// Etiqueta legible ("Mute" o "70%"). La clave de idioma se cablea en H7.
    pub fn label(&self) -> String {
        if self.muted {
            "Mute".to_owned()
        } else {
            format!("{}%", self.level)
        }
    }
}

/// Dispositivo de audio reportado por `wpctl status` (salida o entrada).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDevice {
    pub id: u32,
    pub name: String,
    pub is_default: bool,
}

/// Parsea `wpctl status` y devuelve `(sinks, sources)` dentro de la sección `Audio`.
pub fn parse_wpctl_devices(status_output: &str) -> (Vec<AudioDevice>, Vec<AudioDevice>) {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Section {
        None,
        Audio,
        Other,
    }
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum SubSection {
        None,
        Sinks,
        Sources,
        Other,
    }

    let mut section = Section::None;
    let mut sub = SubSection::None;
    let mut sinks = Vec::new();
    let mut sources = Vec::new();

    for raw_line in status_output.lines() {
        let trimmed_top = raw_line.trim();
        if trimmed_top.is_empty() {
            continue;
        }
        if !raw_line.starts_with(' ')
            && !raw_line.starts_with('│')
            && !raw_line.starts_with('├')
            && !raw_line.starts_with('└')
        {
            section = if trimmed_top.starts_with("Audio") {
                Section::Audio
            } else {
                Section::Other
            };
            sub = SubSection::None;
            continue;
        }
        if section != Section::Audio {
            continue;
        }

        let cleaned = raw_line
            .trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '│' | '├' | '└' | '─'))
            .trim();
        if cleaned.is_empty() {
            continue;
        }
        if cleaned.ends_with(':') {
            sub = match cleaned {
                "Sinks:" => SubSection::Sinks,
                "Sources:" => SubSection::Sources,
                _ => SubSection::Other,
            };
            continue;
        }
        if !matches!(sub, SubSection::Sinks | SubSection::Sources) {
            continue;
        }

        let (is_default, rest) = if let Some(after) = cleaned.strip_prefix('*') {
            (true, after.trim())
        } else {
            (false, cleaned)
        };
        let Some((id_str, name_raw)) = rest.split_once('.') else {
            continue;
        };
        let Ok(id) = id_str.trim().parse::<u32>() else {
            continue;
        };
        let name = name_raw
            .split("[vol:")
            .next()
            .unwrap_or(name_raw)
            .trim()
            .to_owned();
        if name.is_empty() {
            continue;
        }

        let device = AudioDevice {
            id,
            name,
            is_default,
        };
        if sub == SubSection::Sinks {
            sinks.push(device);
        } else {
            sources.push(device);
        }
    }

    (sinks, sources)
}

/// Convierte una coordenada horizontal `click_x` en un porcentaje `0..=100`.
pub fn slider_percent_from_x(click_x: f32, bar_width: f32) -> u8 {
    if !click_x.is_finite() || !bar_width.is_finite() || bar_width <= 0.0 {
        return 0;
    }
    ((click_x / bar_width).clamp(0.0, 1.0) * 100.0).round() as u8
}

/// Geometría adaptativa concéntrica para la píldora OSD y el mezclador de audio:
/// `R_int = max(0, R_ext - P - B)` en cada nivel anidado.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OsdMetrics {
    pub outer_border: f32,
    pub inner_border: f32,
    pub control_border: f32,
    pub frame_gap: f32,
    pub inner_pad: f32,
    pub card_pad: f32,
    pub section_gap: f32,
    pub row_gap: f32,
    pub top_margin: f32,
    pub radius_outer: f32,
    pub radius_inner: f32,
    pub radius_control: f32,
    pub radius_badge: f32,
    pub osd_width: f32,
    pub osd_height: f32,
    pub osd_btn_size: f32,
    pub pct_label_width: f32,
    pub osd_bar_width: f32,
    pub bar_height: f32,
    pub panel_width: f32,
    pub header_height: f32,
    pub channel_card_height: f32,
    pub step_btn_size: f32,
    pub device_header_height: f32,
    pub device_row_height: f32,
    pub footer_height: f32,
    pub panel_bar_width: f32,
    pub max_screen_panel_height: f32,
    pub font_size_title: f32,
    pub font_size_normal: f32,
    pub font_size_small: f32,
}

impl OsdMetrics {
    /// Deriva medidas y radios concéntricos exactos según la resolución lógica.
    pub fn from_screen(screen_w: f32, screen_h: f32) -> Self {
        let w = screen_w.max(640.0);
        let h = screen_h.max(480.0);

        let outer_border = 1.0_f32;
        let inner_border = 1.0_f32;
        let control_border = 1.0_f32;

        let frame_gap = (h * 0.0055).round().clamp(4.0, 10.0);
        let inner_pad = (h * 0.0092).round().clamp(8.0, 16.0);
        let card_pad = (h * 0.0046).round().clamp(4.0, 9.0);
        let section_gap = (h * 0.0085).round().clamp(7.0, 14.0);
        let row_gap = (h * 0.0055).round().clamp(5.0, 10.0);
        let top_margin = (h * 0.022).round().clamp(16.0, 44.0);

        let radius_outer = (h * 0.025).round().clamp(22.0, 44.0);
        let radius_inner = (radius_outer - frame_gap - outer_border).max(0.0);
        let radius_control = (radius_inner - inner_pad - inner_border).max(0.0);
        let radius_badge = (radius_control - card_pad - control_border).max(0.0);

        let chrome_x = 2.0 * (frame_gap + outer_border + inner_pad + inner_border);

        let osd_width = (w * 0.24)
            .round()
            .clamp(300.0, 480.0)
            .min((w * 0.90).floor());
        let osd_height = (h * 0.056).round().clamp(50.0, 80.0);
        let osd_btn_size = (osd_height - chrome_x).max(24.0);
        let pct_label_width = (h * 0.048).round().clamp(46.0, 74.0);
        let osd_bar_width =
            (osd_width - chrome_x - 2.0 * osd_btn_size - pct_label_width - 3.0 * row_gap).max(80.0);
        let bar_height = (h * 0.011).round().clamp(10.0, 18.0);

        let panel_width = (w * 0.31)
            .round()
            .clamp(360.0, 560.0)
            .min((w * 0.92).floor());
        let header_height = (h * 0.032).round().clamp(26.0, 44.0);
        let channel_card_height = (h * 0.094).round().clamp(84.0, 134.0);
        let step_btn_size = (h * 0.026).round().clamp(24.0, 38.0);
        let device_header_height = (h * 0.022).round().clamp(18.0, 30.0);
        let device_row_height = (h * 0.032).round().clamp(28.0, 44.0);
        let footer_height = (h * 0.022).round().clamp(18.0, 30.0);
        let panel_bar_width = (panel_width
            - chrome_x
            - 2.0 * (card_pad * 1.4 + control_border)
            - 2.0 * step_btn_size
            - 2.0 * row_gap)
            .max(120.0);
        let max_screen_panel_height = (h * 0.82).floor();

        let font_size_title = (h * 0.0145).round().clamp(13.0, 21.0);
        let font_size_normal = (h * 0.0122).round().clamp(11.0, 19.0);
        let font_size_small = (h * 0.0102).round().clamp(9.5, 16.0);

        Self {
            outer_border,
            inner_border,
            control_border,
            frame_gap,
            inner_pad,
            card_pad,
            section_gap,
            row_gap,
            top_margin,
            radius_outer,
            radius_inner,
            radius_control,
            radius_badge,
            osd_width,
            osd_height,
            osd_btn_size,
            pct_label_width,
            osd_bar_width,
            bar_height,
            panel_width,
            header_height,
            channel_card_height,
            step_btn_size,
            device_header_height,
            device_row_height,
            footer_height,
            panel_bar_width,
            max_screen_panel_height,
            font_size_title,
            font_size_normal,
            font_size_small,
        }
    }

    /// Calcula la altura exacta del mezclador según cuántos dispositivos se muestran.
    pub fn panel_height_for(&self, sink_rows: usize, source_rows: usize) -> f32 {
        let chrome_y =
            2.0 * (self.frame_gap + self.outer_border + self.inner_pad + self.inner_border);
        let mut content = self.header_height
            + self.section_gap
            + self.channel_card_height
            + self.section_gap
            + self.channel_card_height
            + self.section_gap
            + self.footer_height;

        if sink_rows > 1 {
            let shown = sink_rows.min(3) as f32;
            content += self.section_gap
                + self.device_header_height
                + self.row_gap
                + shown * self.device_row_height
                + (shown - 1.0) * self.row_gap;
        }
        if source_rows > 1 {
            let shown = source_rows.min(3) as f32;
            content += self.section_gap
                + self.device_header_height
                + self.row_gap
                + shown * self.device_row_height
                + (shown - 1.0) * self.row_gap;
        }

        (chrome_y + content)
            .round()
            .min(self.max_screen_panel_height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(output: &str) -> Result<VolumeState, &'static str> {
        VolumeState::parse_wpctl(output).ok_or("no se pudo parsear")
    }

    #[test]
    fn parses_plain_volume() -> Result<(), &'static str> {
        let state = parse("Volume: 0.70")?;
        assert!(!state.muted);
        assert_eq!(state.level, 70);
        Ok(())
    }

    #[test]
    fn parses_muted_volume() -> Result<(), &'static str> {
        let state = parse("Volume: 0.35 [MUTED]")?;
        assert!(state.muted);
        assert_eq!(state.level, 35);
        Ok(())
    }

    #[test]
    fn clamps_to_100() -> Result<(), &'static str> {
        let state = parse("Volume: 1.20")?;
        assert_eq!(state.level, 100);
        Ok(())
    }

    #[test]
    fn rejects_unrecognized_output() {
        assert_eq!(VolumeState::parse_wpctl("sin volumen"), None);
    }

    #[test]
    fn chooses_icon_by_level() {
        assert_eq!(
            VolumeState {
                muted: true,
                level: 0
            }
            .icon(),
            "󰝟"
        );
        assert_eq!(
            VolumeState {
                muted: false,
                level: 70
            }
            .icon(),
            "󰕾"
        );
        assert_eq!(
            VolumeState {
                muted: false,
                level: 30
            }
            .icon(),
            "󰖀"
        );
        assert_eq!(
            VolumeState {
                muted: false,
                level: 29
            }
            .icon(),
            "󰕿"
        );
    }

    #[test]
    fn builds_label() {
        assert_eq!(
            VolumeState {
                muted: true,
                level: 42
            }
            .label(),
            "Mute"
        );
        assert_eq!(
            VolumeState {
                muted: false,
                level: 42
            }
            .label(),
            "42%"
        );
    }

    #[test]
    fn parse_wpctl_devices_extracts_sinks_and_sources() {
        let sample = r#"
PipeWire 'pipewire-0' [1.2.0, user@host]

Audio
 ├─ Devices:
 │      42. Built-in Audio [alsa]
 │
 ├─ Sinks:
 │  *   47. Headphones Analog Stereo          [vol: 0.75]
 │      51. HDMI Display Audio                [vol: 1.00 MUTED]
 │
 ├─ Sources:
 │  *   58. USB Condenser Microphone          [vol: 0.85]
 │      61. Built-in Audio Analog Stereo      [vol: 0.40]
 │
 └─ Streams:

Video
 ├─ Sinks:
 │      90. Should Ignore Video Sink          [vol: 1.00]
"#;
        let (sinks, sources) = parse_wpctl_devices(sample);
        assert_eq!(
            sinks,
            vec![
                AudioDevice {
                    id: 47,
                    name: "Headphones Analog Stereo".to_owned(),
                    is_default: true,
                },
                AudioDevice {
                    id: 51,
                    name: "HDMI Display Audio".to_owned(),
                    is_default: false,
                },
            ]
        );
        assert_eq!(
            sources,
            vec![
                AudioDevice {
                    id: 58,
                    name: "USB Condenser Microphone".to_owned(),
                    is_default: true,
                },
                AudioDevice {
                    id: 61,
                    name: "Built-in Audio Analog Stereo".to_owned(),
                    is_default: false,
                },
            ]
        );
    }

    #[test]
    fn slider_percent_clamps_and_rounds() {
        assert_eq!(slider_percent_from_x(-10.0, 200.0), 0);
        assert_eq!(slider_percent_from_x(0.0, 200.0), 0);
        assert_eq!(slider_percent_from_x(100.0, 200.0), 50);
        assert_eq!(slider_percent_from_x(150.0, 200.0), 75);
        assert_eq!(slider_percent_from_x(260.0, 200.0), 100);
        assert_eq!(slider_percent_from_x(50.0, 0.0), 0);
    }

    #[test]
    fn osd_metrics_concentric_and_fit_screens() {
        let cases = [
            (1024.0_f32, 768.0_f32),
            (1366.0, 768.0),
            (1920.0, 1080.0),
            (2560.0, 1440.0),
            (3840.0, 2160.0),
        ];
        for (w, h) in cases {
            let m = OsdMetrics::from_screen(w, h);
            assert!(m.osd_width <= w * 0.92);
            assert!(m.panel_width <= w * 0.92);
            assert!(m.panel_height_for(0, 0) <= h * 0.85);
            assert!(m.panel_height_for(4, 4) <= h * 0.85);
            assert!(m.osd_bar_width >= 80.0);
            assert!(m.panel_bar_width >= 120.0);
            assert!(
                (m.radius_inner - (m.radius_outer - m.frame_gap - m.outer_border).max(0.0)).abs()
                    < 1e-4
            );
            assert!(
                (m.radius_control - (m.radius_inner - m.inner_pad - m.inner_border).max(0.0)).abs()
                    < 1e-4
            );
            assert!(
                (m.radius_badge - (m.radius_control - m.card_pad - m.control_border).max(0.0))
                    .abs()
                    < 1e-4
            );
        }
    }
}
