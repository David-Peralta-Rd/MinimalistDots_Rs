//! Estado desacoplado de selección y ventana visible (scroll) para listas y tiras en GPUI.

use std::ops::Range;

/// Gestiona el índice seleccionado (`selected`) y el inicio de la ventana visible
/// (`offset`) de forma independiente para evitar que `on_hover` desplace la lista
/// bajo el cursor.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ListViewport {
    selected: usize,
    offset: usize,
    pixel_accum: f32,
}

impl ListViewport {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn offset(&self) -> usize {
        self.offset
    }

    pub fn reset(&mut self) {
        self.selected = 0;
        self.offset = 0;
        self.pixel_accum = 0.0;
    }

    pub fn visible_range(&self, total: usize, visible: usize) -> Range<usize> {
        if total == 0 || visible == 0 {
            return 0..0;
        }
        let count = total.min(visible);
        let start = self.offset.min(total - count);
        start..(start + count)
    }

    /// Cambia la selección bajo el cursor sin modificar nunca el desplazamiento.
    pub fn hover(&mut self, pos: usize, total: usize) -> bool {
        if total == 0 || pos >= total || self.selected == pos {
            return false;
        }
        self.selected = pos;
        true
    }

    /// Selecciona `pos` y ajusta la ventana solo si queda fuera del área visible.
    pub fn select(&mut self, pos: usize, total: usize, visible: usize) -> bool {
        if total == 0 {
            let changed = self.selected != 0 || self.offset != 0;
            self.reset();
            return changed;
        }
        let prev = (self.selected, self.offset);
        self.selected = pos.min(total - 1);
        self.pixel_accum = 0.0;
        self.keep_selected_visible(total, visible);
        (self.selected, self.offset) != prev
    }

    pub fn move_selection(&mut self, delta: isize, total: usize, visible: usize) -> bool {
        if total == 0 {
            return false;
        }
        let max_idx = (total - 1) as isize;
        let next = (self.selected as isize + delta).clamp(0, max_idx) as usize;
        self.select(next, total, visible)
    }

    pub fn clamp(&mut self, total: usize, visible: usize) {
        self.keep_selected_visible(total, visible);
    }

    pub fn scroll_steps(&mut self, steps: isize, total: usize, visible: usize) -> bool {
        if total == 0 || steps == 0 {
            return false;
        }
        let prev = (self.selected, self.offset);
        let count = total.min(visible.max(1));
        let max_offset = total - count;
        let next_offset = (self.offset as isize + steps).clamp(0, max_offset as isize) as usize;
        let max_idx = (total - 1) as isize;
        if next_offset != self.offset {
            let actual_delta = next_offset as isize - self.offset as isize;
            self.offset = next_offset;
            self.selected = (self.selected as isize + actual_delta).clamp(0, max_idx) as usize;
        } else {
            self.selected = (self.selected as isize + steps).clamp(0, max_idx) as usize;
        }
        self.keep_selected_visible(total, visible);
        (self.selected, self.offset) != prev
    }

    pub fn scroll_lines(&mut self, delta: f32, total: usize, visible: usize) -> bool {
        self.pixel_accum = 0.0;
        if delta > 0.0 {
            self.scroll_steps(1, total, visible)
        } else if delta < 0.0 {
            self.scroll_steps(-1, total, visible)
        } else {
            false
        }
    }

    pub fn scroll_pixels(
        &mut self,
        delta_px: f32,
        step_px: f32,
        total: usize,
        visible: usize,
    ) -> bool {
        if total == 0 || !delta_px.is_finite() || delta_px == 0.0 {
            return false;
        }
        let threshold = step_px.max(1.0);
        if self.pixel_accum != 0.0 && self.pixel_accum.signum() != delta_px.signum() {
            self.pixel_accum = 0.0;
        }
        self.pixel_accum += delta_px;
        let steps = (self.pixel_accum / threshold).trunc() as isize;
        if steps == 0 {
            return false;
        }
        self.pixel_accum -= (steps as f32) * threshold;
        self.scroll_steps(steps, total, visible)
    }

    fn keep_selected_visible(&mut self, total: usize, visible: usize) {
        if total == 0 || visible == 0 {
            self.selected = 0;
            self.offset = 0;
            return;
        }
        let count = total.min(visible);
        let max_offset = total - count;
        self.selected = self.selected.min(total - 1);
        self.offset = self.offset.min(max_offset);
        if self.selected < self.offset {
            self.offset = self.selected;
        } else if self.selected >= self.offset + count {
            self.offset = self.selected + 1 - count;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hover_never_shifts_visible_range() {
        let mut vp = ListViewport::new();
        for pos in 0..7 {
            let changed = vp.hover(pos, 100);
            assert_eq!(changed, pos != 0);
            assert_eq!(vp.selected(), pos);
            assert_eq!(vp.offset(), 0);
            assert_eq!(vp.visible_range(100, 7), 0..7);
        }
        // Hover en la misma posición o fuera de rango no hace nada.
        assert!(!vp.hover(6, 100));
        assert!(!vp.hover(100, 100));

        // Con ventana desplazada en medio de la lista tampoco se mueve offset.
        assert!(vp.scroll_steps(40, 100, 7));
        assert_eq!(vp.offset(), 40);
        for pos in 40..47 {
            vp.hover(pos, 100);
            assert_eq!(vp.selected(), pos);
            assert_eq!(vp.offset(), 40);
            assert_eq!(vp.visible_range(100, 7), 40..47);
        }
    }

    #[test]
    fn keyboard_navigation_scrolls_only_at_edges() {
        let mut vp = ListViewport::new();
        for step in 1..=6 {
            assert!(vp.move_selection(1, 100, 7));
            assert_eq!(vp.selected(), step);
            assert_eq!(vp.offset(), 0);
            assert_eq!(vp.visible_range(100, 7), 0..7);
        }
        // Al pasar del borde inferior (índice 7) se desplaza solo 1 fila.
        assert!(vp.move_selection(1, 100, 7));
        assert_eq!(vp.selected(), 7);
        assert_eq!(vp.offset(), 1);
        assert_eq!(vp.visible_range(100, 7), 1..8);

        assert!(vp.select(99, 100, 7));
        assert_eq!(vp.selected(), 99);
        assert_eq!(vp.offset(), 93);
        assert_eq!(vp.visible_range(100, 7), 93..100);

        // Subir dentro de la ventana no desplaza.
        for target in (93..=98).rev() {
            assert!(vp.move_selection(-1, 100, 7));
            assert_eq!(vp.selected(), target);
            assert_eq!(vp.offset(), 93);
            assert_eq!(vp.visible_range(100, 7), 93..100);
        }
        // Al cruzar el borde superior se desplaza 1 fila.
        assert!(vp.move_selection(-1, 100, 7));
        assert_eq!(vp.selected(), 92);
        assert_eq!(vp.offset(), 92);
        assert_eq!(vp.visible_range(100, 7), 92..99);

        assert!(vp.select(0, 100, 7));
        assert_eq!(vp.selected(), 0);
        assert_eq!(vp.offset(), 0);
        assert_eq!(vp.visible_range(100, 7), 0..7);
    }

    #[test]
    fn scroll_lines_and_pixels_step_smoothly() {
        let mut vp = ListViewport::new();
        assert!(!vp.scroll_lines(0.0, 20, 5));
        assert!(vp.scroll_lines(1.0, 20, 5));
        assert_eq!((vp.offset(), vp.selected()), (1, 1));
        assert!(vp.scroll_lines(-1.0, 20, 5));
        assert_eq!((vp.offset(), vp.selected()), (0, 0));
        // Ya en el inicio no cambia.
        assert!(!vp.scroll_lines(-1.0, 20, 5));

        // Con total <= visible el scroll solo mueve selección sin cambiar offset.
        let mut small = ListViewport::new();
        assert!(small.scroll_lines(1.0, 3, 7));
        assert_eq!((small.offset(), small.selected()), (0, 1));
        assert!(small.scroll_lines(1.0, 3, 7));
        assert_eq!((small.offset(), small.selected()), (0, 2));
        assert!(!small.scroll_lines(1.0, 3, 7));

        // Acumulador de píxeles para touchpad.
        assert!(!vp.scroll_pixels(0.0, 40.0, 20, 5));
        assert!(!vp.scroll_pixels(f32::NAN, 40.0, 20, 5));
        assert!(!vp.scroll_pixels(25.0, 40.0, 20, 5));
        assert_eq!((vp.offset(), vp.selected()), (0, 0));
        // Al cruzar el umbral avanza 1 paso y conserva el resto (5 px).
        assert!(vp.scroll_pixels(20.0, 40.0, 20, 5));
        assert_eq!((vp.offset(), vp.selected()), (1, 1));
        // Al cambiar de sentido reinicia el acumulador.
        assert!(!vp.scroll_pixels(-20.0, 40.0, 20, 5));
        assert_eq!((vp.offset(), vp.selected()), (1, 1));
        assert!(vp.scroll_pixels(-25.0, 40.0, 20, 5));
        assert_eq!((vp.offset(), vp.selected()), (0, 0));
    }

    #[test]
    fn clamp_and_reset_handle_shrinking_and_empty_lists() {
        let mut vp = ListViewport::new();
        assert!(vp.select(50, 100, 7));
        assert_eq!(vp.visible_range(100, 7), 44..51);

        vp.clamp(10, 7);
        assert_eq!(vp.selected(), 9);
        assert_eq!(vp.offset(), 3);
        assert_eq!(vp.visible_range(10, 7), 3..10);

        vp.clamp(0, 7);
        assert_eq!((vp.selected(), vp.offset()), (0, 0));
        assert_eq!(vp.visible_range(0, 7), 0..0);

        assert!(vp.select(5, 10, 4));
        assert!(vp.select(0, 0, 4));
        assert_eq!((vp.selected(), vp.offset()), (0, 0));

        assert!(vp.select(8, 10, 4));
        vp.reset();
        assert_eq!((vp.selected(), vp.offset()), (0, 0));
    }
}
