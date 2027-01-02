//! Geometría adaptativa para el reloj de escritorio persistente en GPUI.

/// Medidas proporcionales a la pantalla que coinciden exactamente con `clock.qml`
/// en `1920×1080` (`280×120`, margen lateral `20`, `top` `520`, fuentes `56`/`16`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClockMetrics {
    pub window_width: f32,
    pub window_height: f32,
    pub left_margin: f32,
    pub top_margin: f32,
    pub inner_right_pad: f32,
    pub line_gap: f32,
    pub font_size_time: f32,
    pub font_size_date: f32,
}

impl ClockMetrics {
    /// Calcula las dimensiones del reloj según la resolución lógica del monitor.
    pub fn from_screen(screen_w: f32, screen_h: f32) -> Self {
        let w = screen_w.max(480.0);
        let h = screen_h.max(480.0);

        let window_width = (w * 0.146)
            .round()
            .clamp(240.0, 420.0)
            .min((w * 0.45).floor());
        let window_height = (h * 0.111)
            .round()
            .clamp(108.0, 190.0)
            .min((h * 0.35).floor());
        let left_margin = (w * 0.0104).round().clamp(14.0, 36.0);
        let top_offset = (h * 0.037).round().clamp(24.0, 72.0);
        let max_top = (h - window_height - 12.0).max(12.0);
        let top_margin = (((h - window_height) / 2.0).round() + top_offset).clamp(12.0, max_top);
        let inner_right_pad = 12.0_f32;
        let line_gap = 4.0_f32;
        let font_size_time = (h * 0.0518).round().clamp(46.0, 88.0);
        let font_size_date = (h * 0.0148).round().clamp(14.0, 26.0);

        Self {
            window_width,
            window_height,
            left_margin,
            top_margin,
            inner_right_pad,
            line_gap,
            font_size_time,
            font_size_date,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_metrics_match_1080p_and_fit_screens() {
        let fhd = ClockMetrics::from_screen(1920.0, 1080.0);
        assert_eq!(fhd.window_width, 280.0);
        assert_eq!(fhd.window_height, 120.0);
        assert_eq!(fhd.left_margin, 20.0);
        assert_eq!(fhd.top_margin, 520.0);
        assert_eq!(fhd.font_size_time, 56.0);
        assert_eq!(fhd.font_size_date, 16.0);

        for (w, h) in [
            (1024.0_f32, 768.0_f32),
            (1366.0, 768.0),
            (1920.0, 1080.0),
            (2560.0, 1440.0),
            (3840.0, 2160.0),
        ] {
            let m = ClockMetrics::from_screen(w, h);
            assert!(m.window_width <= w * 0.45);
            assert!(m.window_height <= h * 0.35);
            assert!(m.top_margin >= 12.0);
            assert!(m.top_margin + m.window_height <= h);
            assert!(m.font_size_time > m.font_size_date);
        }
    }
}
