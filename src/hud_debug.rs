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
    hold_fired: bool,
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
            hold_fired: false,
        }
    }

    /// F9: un toque (soltar antes de 350 ms) alterna el overlay; mantenerlo
    /// pulsado cicla la escala de tiempo x1/x10/x30 sin ocultar el HUD.
    /// F10: reinicio forzado del ciclo.
    pub fn tick(&mut self, dt: f32, f9: bool, f10: bool) -> HudInput {
        let mut input = HudInput::None;

        if f10 && !self.prev_f10 {
            input = HudInput::ForceReset;
        }

        if f9 {
            if !self.prev_f9 {
                self.hold_time = 0.0;
                self.hold_fired = false;
            } else {
                self.hold_time += dt;
                if self.hold_time >= 0.35 && !self.hold_fired {
                    self.hold_fired = true;
                    self.scale_index = (self.scale_index + 1) % Self::SCALES.len();
                    input = HudInput::CycleScale(Self::SCALES[self.scale_index]);
                }
            }
        } else {
            if self.prev_f9 && !self.hold_fired {
                self.visible = !self.visible;
                input = HudInput::ToggleOverlay;
            }
            self.hold_time = 0.0;
            self.hold_fired = false;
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

    /// `CFont::PrintString` trabaja en píxeles. No se llama a
    /// `CFont::InitPerFrame` aquí: `CGame::Process` ya lo hace al inicio del
    /// frame y volver a llamarlo borraría el texto que el propio juego acaba
    /// de encolar (subtítulos, mensajes de misión, etc.).
    pub fn draw(&self, snap: &HudSnapshot) {
        if !self.visible {
            return;
        }

        const X: f32 = 18.0;
        const LINE: f32 = 20.0;

        sdk::set_text_scale(0.45, 0.85);

        sdk::set_text_color(255, 235, 120, 255);
        sdk::draw_text(
            X,
            18.0,
            &format!("TIMELOOP  CICLO {}  |  {}", snap.cycle, snap.clock),
        );

        sdk::set_text_color(200, 235, 255, 255);
        sdk::draw_text(
            X,
            18.0 + LINE,
            &format!(
                "REWIND {:.1}s / 15.0s  [{}]  x{}",
                snap.buffer_sec.clamp(0.0, 15.0),
                snap.state,
                snap.scale as u32
            ),
        );

        sdk::set_text_color(180, 255, 180, 255);
        sdk::draw_text(
            X,
            18.0 + LINE * 2.0,
            &format!(
                "EVENTOS {}/{}  PISTAS {}  F9 overlay/vel  F10 reset  R rebobinar",
                snap.active_events, snap.total_events, snap.clue_count
            ),
        );

        sdk::set_text_color(255, 200, 160, 255);
        sdk::draw_text(X, 18.0 + LINE * 3.0, &snap.last_action);

        let mut y = 112.0;
        for line in self.logs.iter().rev().take(5) {
            sdk::set_text_color(220, 220, 220, 255);
            sdk::draw_text(X, y, line);
            y += LINE;
        }
    }
}
