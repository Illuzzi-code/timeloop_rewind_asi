//! Buffer circular de snapshots para el rebobinado táctil.

use std::collections::VecDeque;
use std::sync::Arc;

use crate::physics_rewind::WorldPhysics;

/// No es `Copy`: cada instante comparte un `Arc` con la física completa del
/// mundo, de modo que copiar un snapshot sólo copia un puntero.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub player_pos: [f32; 3],
    pub player_vel: [f32; 3],
    pub player_health: f32,
    pub vehicle: Option<EntitySnapshot>,
    pub npc: Option<EntitySnapshot>,
    pub vehicle_delivered: bool,
    pub npc_contacted: bool,
    pub clock_sec: f32,
    /// `CWeather::New` en el instante del snapshot; se restaura al rebobinar
    /// para que el clima no siga avanzando mientras el reloj va hacia atrás.
    pub weather: i16,
    pub tick: u64,
    pub world: Arc<WorldPhysics>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EntitySnapshot {
    /// Slot original del pool; permite reenlazar el handle del demo tras
    /// restaurar la física aunque la entidad haya sido recreada.
    pub ptr: usize,
    pub model: i32,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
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
    /// Game seconds rewound per real second. 1.0 reproduces the recording at
    /// real speed: holding `R` for two seconds goes back two seconds, and
    /// releasing it stops immediately. There is no automatic jump to the
    /// oldest snapshot.
    pub const REWIND_SPEED: f32 = 1.0;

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

    /// Registra un snapshot cada 50 ms. Al rebobinar consume snapshots en orden
    /// inverso y no vuelve a grabar si el buffer ya llegó al inicio.
    pub fn tick(&mut self, dt: f32, snapshot: Snapshot, rewind_held: bool) -> Option<Snapshot> {
        self.cooldown = (self.cooldown - dt.max(0.0)).max(0.0);

        if rewind_held {
            if self.cooldown > 0.0 || self.buffer.is_empty() {
                self.active = false;
                self.accumulator = 0.0;
                return None;
            }
            if !self.active {
                self.active = true;
                // Sin "priming": el primer frame consume como máximo un
                // snapshot, para que al mantener R el retroceso sea gradual
                // desde el primer instante y no haga un salto doble.
                self.accumulator = 0.0;
            }
            self.accumulator += dt.max(0.0) * Self::REWIND_SPEED;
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
                self.buffer.push_back(snapshot.clone());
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

#[cfg(test)]
mod tests {
    use super::{RewindEngine, Snapshot};

    fn snapshot(tick: u64) -> Snapshot {
        Snapshot {
            tick,
            ..Snapshot::default()
        }
    }

    #[test]
    fn rewind_moves_back_one_snapshot_per_frame_at_real_speed() {
        let mut rewind = RewindEngine::new();
        for tick in 0..20 {
            rewind.tick(0.05, snapshot(tick), false);
        }

        // A 1x, cada frame de 50 ms consume exactamente un snapshot: soltar R
        // detiene el rebobinado en ese instante, sin ráfaga automática.
        let restored = rewind.tick(0.05, snapshot(20), true).unwrap();
        assert_eq!(restored.tick, 19);
        let restored = rewind.tick(0.05, snapshot(20), true).unwrap();
        assert_eq!(restored.tick, 18);
    }

    #[test]
    fn rewind_does_not_record_new_snapshots_after_buffer_is_empty() {
        let mut rewind = RewindEngine::new();
        rewind.tick(0.05, snapshot(1), false);
        rewind.tick(0.05, snapshot(2), true);

        assert!(rewind.is_empty());
        rewind.tick(0.05, snapshot(3), true);
        assert!(rewind.is_empty());
    }
}
