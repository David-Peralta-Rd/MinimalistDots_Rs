//! Máquina de estados del temporizador Pomodoro (lógica pura, sin UI ni tiempo
//! real: el avance de segundos lo decide quien llama a [`Pomodoro::tick`]).
//!
//! El temporizador se ejecuta dentro del demonio GPUI (`md/src/ui_host.rs`);
//! aquí solo viven las fases, la cuenta atrás, las transiciones y las métricas.

/// Fase actual del temporizador.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Concentración.
    Focus,
    /// Descanso.
    Break,
}

/// Qué pasó al avanzar un segundo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TickEvent {
    /// Sigue contando; no hay transición.
    Ticking,
    /// Terminó la concentración y empezó el descanso.
    BreakStarted { session: u32, total: u32 },
    /// Terminó el descanso y empieza la siguiente concentración.
    FocusStarted { session: u32, total: u32 },
    /// Se completaron todas las sesiones.
    Finished { total: u32 },
}

/// Error de construcción: los tiempos y sesiones deben ser positivos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("los tiempos y sesiones deben ser mayores que cero")]
pub struct PomodoroError;

/// Temporizador Pomodoro: alterna concentración y descanso durante `total`
/// sesiones. Empieza en concentración, sesión 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pomodoro {
    focus_secs: u32,
    break_secs: u32,
    total: u32,
    session: u32,
    phase: Phase,
    remaining: u32,
    paused: bool,
    collapsed: bool,
    finished: bool,
}

impl Pomodoro {
    /// Crea un temporizador nuevo. `focus_secs`, `break_secs` y `total` deben
    /// ser mayores que cero.
    pub fn new(focus_secs: u32, break_secs: u32, total: u32) -> Result<Self, PomodoroError> {
        if focus_secs == 0 || break_secs == 0 || total == 0 {
            return Err(PomodoroError);
        }
        Ok(Self {
            focus_secs,
            break_secs,
            total,
            session: 1,
            phase: Phase::Focus,
            remaining: focus_secs,
            paused: false,
            collapsed: false,
            finished: false,
        })
    }

    pub const fn phase(&self) -> Phase {
        self.phase
    }

    pub const fn session(&self) -> u32 {
        self.session
    }

    pub const fn total(&self) -> u32 {
        self.total
    }

    pub const fn remaining(&self) -> u32 {
        self.remaining
    }

    pub const fn paused(&self) -> bool {
        self.paused
    }

    pub const fn collapsed(&self) -> bool {
        self.collapsed
    }

    pub const fn is_finished(&self) -> bool {
        self.finished
    }

    /// El descanso se muestra como tarjeta grande salvo que se minimice.
    pub const fn is_big_break(&self) -> bool {
        !self.finished && !self.collapsed && matches!(self.phase, Phase::Break)
    }

    /// Segundos que dura la fase actual.
    const fn phase_len(&self) -> u32 {
        match self.phase {
            Phase::Focus => self.focus_secs,
            Phase::Break => self.break_secs,
        }
    }

    /// Cuenta atrás en formato `MM:SS`.
    pub fn clock_text(&self) -> String {
        format!("{:02}:{:02}", self.remaining / 60, self.remaining % 60)
    }

    /// Progreso de la fase actual en porcentaje entero (0–100).
    pub fn pct(&self) -> u32 {
        let len = self.phase_len();
        // `len` es siempre > 0 (validado en `new`); se calcula en `u64` para no
        // desbordar `remaining * 100` con valores extremos.
        ((u64::from(self.remaining) * 100) / u64::from(len)) as u32
    }

    /// Avanza un segundo. Devuelve lo que ocurrió (transición o nada).
    pub fn tick(&mut self) -> TickEvent {
        if self.paused || self.finished || self.remaining == 0 {
            return TickEvent::Ticking;
        }
        self.remaining -= 1;
        if self.remaining == 0 {
            self.advance()
        } else {
            TickEvent::Ticking
        }
    }

    /// Transición al terminar una fase (concentración → descanso → siguiente
    /// concentración → fin), como en el `advance()` del QML original.
    fn advance(&mut self) -> TickEvent {
        match self.phase {
            Phase::Focus => {
                self.phase = Phase::Break;
                self.collapsed = false;
                self.remaining = self.break_secs;
                TickEvent::BreakStarted {
                    session: self.session,
                    total: self.total,
                }
            }
            Phase::Break if self.session >= self.total => {
                self.finished = true;
                self.remaining = 0;
                TickEvent::Finished { total: self.total }
            }
            Phase::Break => {
                self.session += 1;
                self.phase = Phase::Focus;
                self.remaining = self.focus_secs;
                TickEvent::FocusStarted {
                    session: self.session,
                    total: self.total,
                }
            }
        }
    }

    /// Pausa o reanuda.
    pub fn toggle_pause(&mut self) {
        self.paused = !self.paused;
    }

    /// Reinicia la fase actual desde cero (y des-minimiza el descanso).
    pub fn restart_phase(&mut self) {
        self.paused = false;
        self.collapsed = false;
        self.remaining = self.phase_len();
    }

    /// Minimiza la tarjeta de descanso al widget pequeño.
    pub fn collapse(&mut self) {
        self.collapsed = true;
    }

    /// Expande un descanso minimizado de vuelta a la tarjeta grande.
    pub fn expand(&mut self) {
        self.collapsed = false;
    }
}

/// Geometría adaptativa concéntrica para el temporizador Pomodoro en GPUI:
/// widget compacto justo encima de Ironbar y tarjeta de descanso centrada.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PomodoroMetrics {
    pub outer_border: f32,
    pub inner_border: f32,
    pub control_border: f32,
    pub bottom_margin: f32,
    pub small_frame_gap: f32,
    pub small_inner_pad: f32,
    pub small_radius_outer: f32,
    pub small_radius_inner: f32,
    pub small_radius_btn: f32,
    pub small_width: f32,
    pub small_height: f32,
    pub small_btn_w: f32,
    pub small_btn_h: f32,
    pub small_bar_width: f32,
    pub small_font_time: f32,
    pub small_font_session: f32,
    pub big_frame_gap: f32,
    pub big_inner_pad: f32,
    pub big_radius_outer: f32,
    pub big_radius_inner: f32,
    pub big_radius_control: f32,
    pub big_width: f32,
    pub big_height: f32,
    pub big_bar_width: f32,
    pub big_btn_height: f32,
    pub big_font_title: f32,
    pub big_font_time: f32,
    pub big_font_normal: f32,
}

impl PomodoroMetrics {
    /// Deriva medidas y radios concéntricos exactos según la resolución lógica.
    pub fn from_screen(screen_w: f32, screen_h: f32) -> Self {
        let w = screen_w.max(480.0);
        let h = screen_h.max(480.0);

        let outer_border = 1.0_f32;
        let inner_border = 1.0_f32;
        let control_border = 1.0_f32;

        let bottom_margin = (h * 0.064).round().clamp(54.0, 148.0);
        let small_frame_gap = 4.0_f32;
        let small_inner_pad = 6.0_f32;
        let small_radius_outer = 18.0_f32;
        let small_radius_inner = (small_radius_outer - small_frame_gap - outer_border).max(0.0);
        let small_radius_btn = (small_radius_inner - small_inner_pad - inner_border).max(0.0);
        let small_width = (w * 0.088)
            .round()
            .clamp(146.0, 224.0)
            .min((w * 0.45).floor());
        let small_height = (h * 0.062).round().clamp(62.0, 96.0);
        let small_chrome = 2.0 * (small_frame_gap + outer_border + small_inner_pad + inner_border);
        let small_btn_w = (small_width * 0.145).round().clamp(22.0, 32.0);
        let small_btn_h = ((small_height - small_chrome - 6.0) / 3.0)
            .floor()
            .clamp(13.0, 22.0);
        let small_bar_width = (small_width - small_chrome - small_btn_w - 6.0).max(70.0);
        let small_font_time = (h * 0.0155).round().clamp(14.0, 24.0);
        let small_font_session = (h * 0.0096).round().clamp(9.5, 15.0);

        let big_frame_gap = (h * 0.0065).round().clamp(5.0, 10.0);
        let big_inner_pad = (h * 0.012).round().clamp(10.0, 20.0);
        let big_radius_outer = (h * 0.026).round().clamp(26.0, 46.0);
        let big_radius_inner = (big_radius_outer - big_frame_gap - outer_border).max(0.0);
        let big_radius_control = (big_radius_inner - big_inner_pad - inner_border).max(0.0);
        let big_width = (w * 0.28)
            .round()
            .clamp(460.0, 680.0)
            .min((w * 0.90).floor());
        let big_height = (h * 0.30)
            .round()
            .clamp(290.0, 440.0)
            .min((h * 0.85).floor());
        let big_chrome_x = 2.0 * (big_frame_gap + outer_border + big_inner_pad + inner_border);
        let big_bar_width = (big_width - big_chrome_x).max(260.0);
        let big_btn_height = (h * 0.032).round().clamp(28.0, 44.0);
        let big_font_title = (h * 0.022).round().clamp(20.0, 32.0);
        let big_font_time = (h * 0.064).round().clamp(56.0, 96.0);
        let big_font_normal = (h * 0.0125).round().clamp(11.0, 19.0);

        Self {
            outer_border,
            inner_border,
            control_border,
            bottom_margin,
            small_frame_gap,
            small_inner_pad,
            small_radius_outer,
            small_radius_inner,
            small_radius_btn,
            small_width,
            small_height,
            small_btn_w,
            small_btn_h,
            small_bar_width,
            small_font_time,
            small_font_session,
            big_frame_gap,
            big_inner_pad,
            big_radius_outer,
            big_radius_inner,
            big_radius_control,
            big_width,
            big_height,
            big_bar_width,
            big_btn_height,
            big_font_title,
            big_font_time,
            big_font_normal,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_zero_values() {
        assert_eq!(Pomodoro::new(0, 5, 4), Err(PomodoroError));
        assert_eq!(Pomodoro::new(25, 0, 4), Err(PomodoroError));
        assert_eq!(Pomodoro::new(25, 5, 0), Err(PomodoroError));
    }

    #[test]
    fn starts_in_focus_session_one() -> Result<(), PomodoroError> {
        let pomodoro = Pomodoro::new(25, 5, 4)?;
        assert_eq!(pomodoro.phase(), Phase::Focus);
        assert_eq!(pomodoro.session(), 1);
        assert_eq!(pomodoro.remaining(), 25);
        assert!(!pomodoro.paused());
        assert!(!pomodoro.is_big_break());
        Ok(())
    }

    #[test]
    fn counts_down() -> Result<(), PomodoroError> {
        let mut pomodoro = Pomodoro::new(25, 5, 4)?;
        assert_eq!(pomodoro.tick(), TickEvent::Ticking);
        assert_eq!(pomodoro.remaining(), 24);
        assert_eq!(pomodoro.clock_text(), "00:24");
        Ok(())
    }

    #[test]
    fn focus_end_starts_break() -> Result<(), PomodoroError> {
        let mut pomodoro = Pomodoro::new(2, 3, 4)?;
        assert_eq!(pomodoro.tick(), TickEvent::Ticking); // 1
        assert_eq!(
            pomodoro.tick(),
            TickEvent::BreakStarted {
                session: 1,
                total: 4
            }
        );
        assert_eq!(pomodoro.phase(), Phase::Break);
        assert_eq!(pomodoro.remaining(), 3);
        assert!(pomodoro.is_big_break());
        Ok(())
    }

    #[test]
    fn break_end_starts_next_focus() -> Result<(), PomodoroError> {
        let mut pomodoro = Pomodoro::new(2, 1, 4)?;
        pomodoro.tick(); // 1
        pomodoro.tick(); // → break (remaining 1)
        assert_eq!(
            pomodoro.tick(),
            TickEvent::FocusStarted {
                session: 2,
                total: 4
            }
        );
        assert_eq!(pomodoro.phase(), Phase::Focus);
        assert_eq!(pomodoro.session(), 2);
        assert_eq!(pomodoro.remaining(), 2);
        Ok(())
    }

    #[test]
    fn last_break_finishes() -> Result<(), PomodoroError> {
        // 1 sesión: concentración de 1 s y descanso de 1 s.
        let mut pomodoro = Pomodoro::new(1, 1, 1)?;
        assert_eq!(
            pomodoro.tick(),
            TickEvent::BreakStarted {
                session: 1,
                total: 1
            }
        );
        assert_eq!(pomodoro.tick(), TickEvent::Finished { total: 1 });
        assert!(pomodoro.is_finished());
        // Tras terminar, `tick` no avanza más.
        assert_eq!(pomodoro.tick(), TickEvent::Ticking);
        Ok(())
    }

    #[test]
    fn pause_blocks_tick() -> Result<(), PomodoroError> {
        let mut pomodoro = Pomodoro::new(25, 5, 4)?;
        pomodoro.toggle_pause();
        assert!(pomodoro.paused());
        assert_eq!(pomodoro.tick(), TickEvent::Ticking);
        assert_eq!(pomodoro.remaining(), 25);
        pomodoro.toggle_pause();
        assert!(!pomodoro.paused());
        assert_eq!(pomodoro.tick(), TickEvent::Ticking);
        assert_eq!(pomodoro.remaining(), 24);
        Ok(())
    }

    #[test]
    fn restart_resets_phase() -> Result<(), PomodoroError> {
        let mut pomodoro = Pomodoro::new(25, 5, 4)?;
        pomodoro.tick(); // 24
        pomodoro.toggle_pause();
        pomodoro.restart_phase();
        assert_eq!(pomodoro.remaining(), 25);
        assert!(!pomodoro.paused());
        assert!(!pomodoro.collapsed());
        Ok(())
    }

    #[test]
    fn collapse_minimizes_break() -> Result<(), PomodoroError> {
        let mut pomodoro = Pomodoro::new(1, 5, 1)?;
        pomodoro.tick(); // → break
        assert!(pomodoro.is_big_break());
        pomodoro.collapse();
        assert!(!pomodoro.is_big_break());
        assert!(pomodoro.collapsed());
        Ok(())
    }

    #[test]
    fn percentage_is_full_at_start() -> Result<(), PomodoroError> {
        let pomodoro = Pomodoro::new(25, 5, 4)?;
        assert_eq!(pomodoro.pct(), 100);
        Ok(())
    }

    #[test]
    fn pomodoro_metrics_concentric_and_above_ironbar() {
        for (w, h) in [
            (1024.0_f32, 768.0_f32),
            (1366.0, 768.0),
            (1920.0, 1080.0),
            (2560.0, 1440.0),
            (3840.0, 2160.0),
        ] {
            let m = PomodoroMetrics::from_screen(w, h);
            assert!(m.bottom_margin >= 54.0);
            assert!(m.small_width <= w * 0.45);
            assert!(m.big_width <= w * 0.90);
            assert!(m.big_height <= h * 0.85);
            assert!(
                (m.small_radius_inner
                    - (m.small_radius_outer - m.small_frame_gap - m.outer_border).max(0.0))
                .abs()
                    < 1e-4
            );
            assert!(
                (m.small_radius_btn
                    - (m.small_radius_inner - m.small_inner_pad - m.inner_border).max(0.0))
                .abs()
                    < 1e-4
            );
            assert!(
                (m.big_radius_inner
                    - (m.big_radius_outer - m.big_frame_gap - m.outer_border).max(0.0))
                .abs()
                    < 1e-4
            );
            assert!(
                (m.big_radius_control
                    - (m.big_radius_inner - m.big_inner_pad - m.inner_border).max(0.0))
                .abs()
                    < 1e-4
            );
        }
    }
}
