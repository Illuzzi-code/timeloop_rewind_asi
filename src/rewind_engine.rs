//! Buffer circular de snapshots para el rebobinado táctil.

use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub player_pos: [f32; 3],
    pub player_vel: [f32; 3],
    pub player_health: f32,
    pub vehicle_pos: Option<[f32; 3]>,
    pub clock_sec: f32,
    pub tick: u64,
}

pub struct RewindEngine {
    buffer: VecDeque<Snapshot>,
    accumulator: f32,
    active: bool,
    cooldown: f32,
    last_tick: u64,
    consumed: usize,
}

impl Default for RewindEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl RewindEngine {
    pub const INTERVAL: f32 = 0.05; // 50 ms
    pub const WINDOW: f32 = 15.0;   // 15 s
    pub const CAPACITY: usize = (Self::WINDOW / Self::INTERVAL) as usize; // 300

    pub fn new() -> Self {
        Self {
            buffer: VecDeque::with_capacity(Self::CAPACITY),
            accumulator: 0.0,
            active: false,
            cooldown: 0.0,
            last_tick: 0,
            consumed: 0,
        }
    }

    /// Registra un snapshot cada 50 ms. Devuelve `Some(snapshot)` cuando tecla
    /// `R` está pulsada: el snapshot más reciente del buffer, consumido en
    /// orden inverso (el jugador retrocede paso a paso).
    pub fn tick(&mut self, dt: f32, snapshot: Snapshot, rewind_held: bool) -> Option<Snapshot> {
        self.cooldown = (self.cooldown - dt.max(0.0)).max(0.0);

        if rewind_held && self.cooldown <= 0.0 && !self.buffer.is_empty() {
            if !self.active {
                self.active = true;
                self.accumulator = Self::INTERVAL;
            }
            self.accumulator += dt.max(0.0);
            let mut result = None;
            while self.accumulator >= Self::INTERVAL {
                self.accumulator -= Self::INTERVAL;
                if let Some(old) = self.buffer.pop_back() {
                    self.last_tick = old.tick;
                    self.consumed += 1;
                    result = Some(old);
                } else {
                    break;
                }
            }
            if result.is_some() {
                return result;
            }
        } else {
            self.active = false;
            self.accumulator = 0.0;
            // Sólo se graba cuando NO se está rebobinando, para no rellenar
            // el buffer con el estado ya retrocedido.
            self.accumulator += dt.max(0.0);
            while self.accumulator >= Self::INTERVAL {
                self.accumulator -= Self::INTERVAL;
                if self.buffer.len() >= Self::CAPACITY {
                    self.buffer.pop_front();
                }
                self.buffer.push_back(snapshot);
            }
        }
        None
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn buffered_seconds(&self) -> f32 {
        self.buffer.len() as f32 * Self::INTERVAL
    }

    pub fn len(&self) -> usize {
        self.buffer.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buffer.is_empty()
    }

    pub fn reset_cooldown(&mut self) {
        self.cooldown = 0.25;
        self.active = false;
        self.accumulator = 0.0;
    }

    pub fn clear(&mut self) {
        self.buffer.clear();
        self.accumulator = 0.0;
        self.active = false;
        self.last_tick = 0;
        self.consumed = 0;
    }

    pub fn last_consumed_tick(&self) -> u64 {
        self.last_tick
    }

    pub fn consumed_count(&self) -> usize {
        self.consumed
    }
}
