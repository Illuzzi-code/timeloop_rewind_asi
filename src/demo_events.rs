//! Eventos de demostración: coche objetivo y contacto en el puerto.
//!
//! El modelo se pide al streaming y la entidad se crea en cuanto está cargada.
//! Si aún no lo está, `on_update` reintenta cada frame sin bloquear el juego.

use crate::sa_sdk as sdk;
use crate::sa_sdk::{EntityHandle, CVector};
use crate::rewind_engine::EntitySnapshot;

pub const EVENT_VEHICLE: u32 = 1; // 10 s .. 90 s
pub const EVENT_NPC: u32 = 2;     // 20 s .. 60 s
pub const CLUE_PUERTO: &str = "clue_puerto_codigo";

#[derive(Debug, Default)]
pub struct DemoUpdate {
    pub message: Option<String>,
    pub clue_unlocked: bool,
}

pub struct DemoEvents {
    vehicle: Option<EntityHandle>,
    npc: Option<EntityHandle>,
    delivery_point: [f32; 3],
    vehicle_delivered: bool,
    npc_contacted: bool,
}

impl Default for DemoEvents {
    fn default() -> Self {
        Self::new()
    }
}

impl DemoEvents {
    pub fn new() -> Self {
        Self {
            vehicle: None,
            npc: None,
            // Vecino del puerto de Los Santos.
            delivery_point: [2728.0, -1205.0, 8.0],
            vehicle_delivered: false,
            npc_contacted: false,
        }
    }

    fn try_spawn_vehicle(&mut self, player_pos: [f32; 3]) -> DemoUpdate {
        if self.vehicle.is_some() {
            return DemoUpdate::default();
        }
        let spawn = [
            player_pos[0] + 6.0,
            player_pos[1] + 6.0,
            player_pos[2] + 1.0,
        ];
        self.vehicle = sdk::spawn_vehicle(sdk::MODEL_INFERNUS, spawn);
        if self.vehicle.is_some() {
            DemoUpdate {
                message: Some("[DEMO] Vehiculo objetivo disponible".to_owned()),
                clue_unlocked: false,
            }
        } else {
            DemoUpdate::default()
        }
    }

    fn try_spawn_npc(&mut self, player_pos: [f32; 3]) -> DemoUpdate {
        if self.npc.is_some() {
            return DemoUpdate::default();
        }
        let spawn = [
            player_pos[0] + 2.5,
            player_pos[1] + 2.5,
            player_pos[2] + 0.2,
        ];
        self.npc = sdk::spawn_ped(sdk::MODEL_MALE01, spawn);
        if self.npc.is_some() {
            DemoUpdate {
                message: Some("[DEMO] Contacto cercano (acercate)".to_owned()),
                clue_unlocked: false,
            }
        } else {
            DemoUpdate::default()
        }
    }

    pub fn on_start(&mut self, id: u32, player_pos: [f32; 3]) -> DemoUpdate {
        match id {
            EVENT_VEHICLE => {
                self.vehicle_delivered = false;
                let mut out = self.try_spawn_vehicle(player_pos);
                if out.message.is_none() {
                    out.message = Some("[DEMO] Cargando modelo del vehiculo...".to_owned());
                }
                out
            }
            EVENT_NPC => {
                self.npc_contacted = false;
                let mut out = self.try_spawn_npc(player_pos);
                if out.message.is_none() {
                    out.message = Some("[DEMO] Cargando modelo del NPC...".to_owned());
                }
                out
            }
            _ => DemoUpdate::default(),
        }
    }

    pub fn on_update(&mut self, id: u32, dt: f32, player_pos: [f32; 3]) -> DemoUpdate {
        let mut out = DemoUpdate::default();
        match id {
            EVENT_VEHICLE => {
                if self.vehicle.is_none() {
                    out = self.try_spawn_vehicle(player_pos);
                }
                if let Some(veh) = self.vehicle {
                    if !self.vehicle_delivered {
                        let pos = sdk::handle_position(veh);
                        let dx = self.delivery_point[0] - pos[0];
                        let dy = self.delivery_point[1] - pos[1];
                        let dz = self.delivery_point[2] - pos[2];
                        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                        if dist <= 3.0 {
                            self.vehicle_delivered = true;
                            out.message = Some("[DEMO] Entrega completada".to_owned());
                        } else {
                            let step = (12.0f32 * dt.max(0.0)).min(dist);
                            let next = [
                                pos[0] + dx / dist * step,
                                pos[1] + dy / dist * step,
                                pos[2] + dz / dist * step,
                            ];
                            sdk::handle_set_position(veh, next);
                            sdk::handle_set_velocity(veh, [0.0; 3]);
                        }
                    }
                }
            }
            EVENT_NPC => {
                if self.npc.is_none() {
                    out = self.try_spawn_npc(player_pos);
                }
                if let Some(npc) = self.npc {
                    if !self.npc_contacted {
                        let pos = sdk::handle_position(npc);
                        let d = CVector::new(
                            pos[0] - player_pos[0],
                            pos[1] - player_pos[1],
                            pos[2] - player_pos[2],
                        );
                        if (d.x * d.x + d.y * d.y + d.z * d.z) <= 8.0f32 * 8.0f32 {
                            self.npc_contacted = true;
                            out.clue_unlocked = true;
                            out.message =
                                Some("[DEMO] Pista desbloqueada: codigo del puerto".to_owned());
                        }
                    }
                }
            }
            _ => {}
        }
        out
    }

    pub fn on_end(&mut self, id: u32) {
        match id {
            EVENT_VEHICLE => {
                if let Some(veh) = self.vehicle.take() {
                    sdk::delete_entity(veh);
                }
            }
            EVENT_NPC => {
                if let Some(npc) = self.npc.take() {
                    sdk::delete_entity(npc);
                }
            }
            _ => {}
        }
    }

    /// Limpieza completa al reiniciar el ciclo (expiración, muerte o F10).
    pub fn cleanup(&mut self) {
        if let Some(veh) = self.vehicle.take() {
            sdk::delete_entity(veh);
        }
        if let Some(npc) = self.npc.take() {
            sdk::delete_entity(npc);
        }
        self.vehicle_delivered = false;
        self.npc_contacted = false;
    }

    pub fn vehicle_position(&self) -> Option<[f32; 3]> {
        self.vehicle.map(sdk::handle_position)
    }

    pub fn vehicle_snapshot(&self) -> Option<EntitySnapshot> {
        self.vehicle.map(|handle| EntitySnapshot {
            ptr: handle.ptr,
            model: handle.model,
            position: sdk::handle_position(handle),
            velocity: sdk::handle_velocity(handle),
        })
    }

    pub fn npc_snapshot(&self) -> Option<EntitySnapshot> {
        self.npc.map(|handle| EntitySnapshot {
            ptr: handle.ptr,
            model: handle.model,
            position: sdk::handle_position(handle),
            velocity: sdk::handle_velocity(handle),
        })
    }

    /// Reenlaza los handles del demo con el mundo ya restaurado por
    /// `WorldPhysics::restore`. No se crea una entidad nueva si el motor ya
    /// recolocó la original; el spawn queda como último recurso.
    pub fn rewind_to(
        &mut self,
        vehicle_snapshot: Option<EntitySnapshot>,
        npc_snapshot: Option<EntitySnapshot>,
        player_pos: [f32; 3],
        vehicle_delivered: bool,
        npc_contacted: bool,
    ) {
        self.vehicle = rebind_entity(
            self.vehicle,
            vehicle_snapshot,
            sdk::EntityKind::Vehicle,
            player_pos,
        );
        self.npc = rebind_entity(
            self.npc,
            npc_snapshot,
            sdk::EntityKind::Ped,
            player_pos,
        );
        self.vehicle_delivered = vehicle_delivered;
        self.npc_contacted = npc_contacted;
    }

    pub fn vehicle_alive(&self) -> bool {
        self.vehicle.map(|h| !h.is_null()).unwrap_or(false)
    }

    pub fn npc_alive(&self) -> bool {
        self.npc.map(|h| !h.is_null()).unwrap_or(false)
    }

    pub fn vehicle_delivered(&self) -> bool {
        self.vehicle_delivered
    }

    pub fn npc_contacted(&self) -> bool {
        self.npc_contacted
    }
}

fn rebind_entity(
    current: Option<EntityHandle>,
    snapshot: Option<EntitySnapshot>,
    kind: sdk::EntityKind,
    player_pos: [f32; 3],
) -> Option<EntityHandle> {
    let snap = match snapshot {
        Some(s) => s,
        None => {
            if let Some(handle) = current {
                sdk::delete_entity(handle);
            }
            return None;
        }
    };

    // El caso normal: el slot original sigue vivo y `WorldPhysics::restore` ya
    // restauró su matrix, velocidad angular y salud. No se vuelve a tocar.
    if let Some(handle) = current {
        if sdk::handle_alive(handle) && handle.ptr == snap.ptr {
            return Some(handle);
        }
    }

    // El slot pudo liberarse y el motor haber recreado la entidad en otro
    // slot; la buscamos por modelo y posición antes de spawnear una copia.
    if let Some(handle) = sdk::find_entity_by_model_near(kind, snap.model, snap.position, 40.0) {
        return Some(handle);
    }

    if distance_squared(player_pos, snap.position) <= 100.0 * 100.0 {
        let spawned = match kind {
            sdk::EntityKind::Vehicle => sdk::spawn_vehicle(snap.model, snap.position),
            sdk::EntityKind::Ped => sdk::spawn_ped(snap.model, snap.position),
            // Los objetos/proyectiles no se recrean: sólo se rebobinan si el
            // slot original sigue vivo.
            sdk::EntityKind::Object => None,
        };
        if let Some(handle) = spawned {
            sdk::handle_set_position(handle, snap.position);
            sdk::handle_set_velocity(handle, snap.velocity);
            return Some(handle);
        }
    }
    None
}

fn distance_squared(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}
