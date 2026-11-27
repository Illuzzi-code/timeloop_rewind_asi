//! HUD y entradas de depuración usando `CFont` nativo del juego.

use crate::sa_sdk as sdk;

#[derive(Debug, PartialEq)]
pub enum HudInput {
    None,
    ToggleOverlay,
    CycleScale(f32),
    ForceReset,
}

#[derive(Debug, Clone)]
pub struct HudSnapshot {
    pub clock: String,
    pub buffer_sec: f32,
    pub state: &'static str,
    pub scale: f32,
    pub cycle: u32,
    pub active_events: usize,
    pub total_events: usize,
    pub clue_count: usize,
    pub last_action: String,
}

pub struct HudDebug {
    visible: bool,
    scale_index: usize,
    logs: Vec<String>,
    prev_f9: bool,
    prev_f10: bool,
    hold_time: f32,
}

impl Default for HudDebug {
    fn default() -> Self {
        Self::new()
    }
}

impl HudDebug {
    pub const SCALES: [f32; 3] = [1.0, 10.0, 30.0];

    pub fn new() -> Self {
        Self {
            visible: true,
            scale_index: 0,
            logs: Vec::new(),
            prev_f9: false,
            prev_f10: false,
            hold_time: 0.0,
        }
    }

    /// F9: pulso corto alterna el overlay; mantenerlo cicla la escala de tiempo.
    /// F10: reinicio forzado del ciclo.
    pub fn tick(&mut self, dt: f32, f9: bool, f10: bool) -> HudInput {
        let mut input = HudInput::None;

        if f10 && !self.prev_f10 {
            input = HudInput::ForceReset;
        }

        if f9 && !self.prev_f9 {
            self.visible = !self.visible;
            self.hold_time = 0.0;
            input = HudInput::ToggleOverlay;
        } else if f9 {
            self.hold_time += dt;
            if self.hold_time >= 0.35 {
                self.hold_time = 0.0;
                self.scale_index = (self.scale_index + 1) % Self::SCALES.len();
                input = HudInput::CycleScale(Self::SCALES[self.scale_index]);
            }
        } else {
            self.hold_time = 0.0;
        }

        self.prev_f9 = f9;
        self.prev_f10 = f10;
        input
    }

    pub fn log(&mut self, msg: impl Into<String>) {
        self.logs.push(msg.into());
        if self.logs.len() > 8 {
            self.logs.remove(0);
        }
        sdk::debug_print(&format!("[timeloop] {}", self.logs.last().unwrap()));
    }

    pub fn overlay_visible(&self) -> bool {
        self.visible
    }

    pub fn toggle_overlay(&mut self) {
        self.visible = !self.visible;
    }

    pub fn reset_scale(&mut self) {
        self.scale_index = 0;
    }

    pub fn draw(&self, snap: &HudSnapshot) {
        if !self.visible {
            return;
        }

        sdk::font_init_per_frame();
        sdk::set_text_scale(0.45, 0.85);

        sdk::set_text_color(255, 235, 120, 255);
        sdk::draw_text(
            0.015,
            0.02,
            &format!("TIMELOOP  CICLO {}  |  {}", snap.cycle, snap.clock),
        );

        sdk::set_text_color(200, 235, 255, 255);
        sdk::draw_text(
            0.015,
            0.055,
            &format!(
                "REWIND {:.1}s / 15.0s  [{}]  x{}",
                snap.buffer_sec.clamp(0.0, 15.0),
                snap.state,
                snap.scale as u32
            ),
        );

        sdk::set_text_color(180, 255, 180, 255);
        sdk::draw_text(
            0.015,
            0.09,
            &format!(
                "EVENTOS {}/{}  PISTAS {}  F9 overlay/velocidad  F10 reset  R rebobinar",
                snap.active_events, snap.total_events, snap.clue_count
            ),
        );

        sdk::set_text_color(255, 200, 160, 255);
        sdk::draw_text(0.015, 0.125, &snap.last_action);

        let mut y = 0.16;
        for line in self.logs.iter().rev().take(4) {
            sdk::set_text_color(220, 220, 220, 255);
            sdk::draw_text(0.015, y, line);
            y += 0.028;
        }
    }
}
