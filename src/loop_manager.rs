//! Reloj del bucle temporal: exactamente 1800 s (30 minutos) por ciclo.

pub struct LoopManager {
    elapsed: f32,
    time_scale: f32,
    frozen: bool,
    finished: bool,
    cycle: u32,
}

impl Default for LoopManager {
    fn default() -> Self {
        Self::new()
    }
}

impl LoopManager {
    pub const DURATION: f32 = 1800.0;

    pub fn new() -> Self {
        Self {
            elapsed: 0.0,
            time_scale: 1.0,
            frozen: false,
            finished: false,
            cycle: 1,
        }
    }

    /// Avanza el reloj. Devuelve `true` exactamente en el frame en que se
    /// alcanzan los 1800 s.
    pub fn tick(&mut self, dt: f32) -> bool {
        if self.finished || self.frozen {
            return false;
        }
        let before = self.elapsed;
        self.elapsed = (self.elapsed + dt.max(0.0) * self.time_scale).min(Self::DURATION);
        if before < Self::DURATION && self.elapsed >= Self::DURATION {
            self.finished = true;
            true
        } else {
            false
        }
    }

    /// Reinicia el ciclo y devuelve el número de ciclo nuevo.
    pub fn reset(&mut self) -> u32 {
        self.elapsed = 0.0;
        self.finished = false;
        self.frozen = false;
        self.cycle = self.cycle.wrapping_add(1).max(1);
        self.cycle
    }

    pub fn set_time_scale(&mut self, scale: f32) {
        self.time_scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
    }

    pub fn time_scale(&self) -> f32 {
        self.time_scale
    }

    pub fn set_frozen(&mut self, frozen: bool) {
        self.frozen = frozen;
    }

    pub fn is_frozen(&self) -> bool {
        self.frozen
    }

    pub fn elapsed(&self) -> f32 {
        self.elapsed
    }

    pub fn rewind_to(&mut self, elapsed: f32) {
        self.elapsed = if elapsed.is_finite() {
            elapsed.clamp(0.0, Self::DURATION)
        } else {
            0.0
        };
        self.finished = false;
        self.frozen = true;
    }

    pub fn remaining(&self) -> f32 {
        (Self::DURATION - self.elapsed).max(0.0)
    }

    pub fn cycle(&self) -> u32 {
        self.cycle
    }

    pub fn is_finished(&self) -> bool {
        self.finished
    }

    pub fn progress(&self) -> f32 {
        (self.elapsed / Self::DURATION).clamp(0.0, 1.0)
    }

    /// Texto del HUD: `MM:SS / 30:00`.
    pub fn hud_clock(&self) -> String {
        let secs = self.elapsed as u32;
        format!("{:02}:{:02} / 30:00", secs / 60, secs % 60)
    }

    /// Reloj del juego: 14:00:00 -> 14:30:00 (horas, minutos, segundos).
    pub fn game_clock(&self) -> (u8, u8, u16) {
        let secs = self.elapsed.min(Self::DURATION) as u32;
        (14, (secs / 60) as u8, (secs % 60) as u16)
    }
}
