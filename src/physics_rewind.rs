//! Rebobinado físico de todo el mundo: vehículos y peatones del tráfico,
//! entidades de los eventos y el propio jugador.
//!
//! Cada snapshot guarda el estado físico leído de los pools del juego. Al
//! rebobinar se restauran posición, orientación (matrix completa), velocidad
//! lineal y angular, fuerzas acumuladas y salud. Las entidades que ya no
//! existen pero sí existían en el snapshot se vuelven a crear (vehículos);
//! las que aparecieron después se dejan vivas para no destruir el coche del
//! jugador. Toda lectura/escritura de memoria sigue estando en `sa_sdk.rs`.

use std::collections::HashMap;
use std::sync::Arc;

use crate::sa_sdk as sdk;
use crate::sa_sdk::{EntityKind, EntityPhysics, ExplosionSnapshot, ProjectileSnapshot};

/// Estado físico de un instante. Se guarda detrás de `Arc` para que copiar un
/// snapshot sea barato: el buffer de 300 entradas comparte los vectores.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorldPhysics {
    entities: Vec<EntityPhysics>,
    explosions: Vec<ExplosionSnapshot>,
    projectiles: Vec<ProjectileSnapshot>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PhysicsRestore {
    pub restored: usize,
    pub respawned: usize,
    pub skipped: usize,
    pub explosions: usize,
    pub projectiles: usize,
}

impl WorldPhysics {
    pub fn capture() -> Self {
        Self {
            entities: sdk::capture_world_physics(),
            explosions: sdk::capture_explosions(),
            projectiles: sdk::capture_projectiles(),
        }
    }

    pub fn len(&self) -> usize {
        self.entities.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }

    pub fn count_kind(&self, kind: EntityKind) -> usize {
        self.entities.iter().filter(|e| e.kind == kind).count()
    }

    /// Estado del jugador dentro de este snapshot (si estaba vivo).
    pub fn player(&self, ptr: usize) -> Option<&EntityPhysics> {
        self.entities.iter().find(|e| e.ptr == ptr)
    }

    /// Aplica este snapshot al mundo actual.
    pub fn restore(&self) -> PhysicsRestore {
        let live: HashMap<usize, i32> = sdk::live_entity_models();
        let player_pos = sdk::find_player_ped()
            .map(sdk::entity_position)
            .unwrap_or([0.0; 3]);
        let mut result = PhysicsRestore::default();

        for e in &self.entities {
            // Los CObject del object pool (proyectiles, objetos sueltos) se
            // capturan para el log, pero NO se restauran: el juego los libera y
            // reutiliza constantemente a través de CPopulation, y escribir su
            // física sobre un slot reasignado corrompe `m_pReferences` (+0x24)
            // y crashea `CEntity::ResolveReferences()` al borrarlos.
            if e.kind == EntityKind::Object {
                result.skipped += 1;
                continue;
            }
            match live.get(&e.ptr) {
                // Mismo slot y mismo modelo: es la entidad original.
                Some(model) if *model == e.model => {
                    sdk::restore_entity_physics(e);
                    result.restored += 1;
                }
                // El slot fue reutilizado por otra entidad: no se toca.
                Some(_) => result.skipped += 1,
                // La entidad desapareció: sólo se recrean vehículos, y sólo
                // si están cerca del jugador y su modelo ya está cargado.
                None if e.kind == EntityKind::Vehicle
                    && e.model > 0
                    && within_range(player_pos, e.pos, 150.0) =>
                {
                    if let Some(handle) = sdk::spawn_vehicle(e.model, e.pos) {
                        let mut fresh = *e;
                        fresh.ptr = handle.ptr;
                        sdk::restore_entity_physics(&fresh);
                        result.respawned += 1;
                    } else {
                        result.skipped += 1;
                    }
                }
                None => result.skipped += 1,
            }
        }

        // Efectos efímeros: se reescriben sus timers/posiciones para que una
        // explosion o una bala vuelva al instante del snapshot. Los punteros
        // de creator/victim/FX se dejan intactos en `sa_sdk.rs`.
        for ex in &self.explosions {
            sdk::restore_explosion(ex);
            result.explosions += 1;
        }
        for p in &self.projectiles {
            if p.object_ptr != 0 && live.contains_key(&p.object_ptr) {
                sdk::restore_projectile(p);
                result.projectiles += 1;
            } else {
                result.skipped += 1;
            }
        }
        result
    }
}

/// Conveniencia para el motor: captura y devuelve el `Arc` que se guarda en
/// el buffer de rebobinado.
pub fn capture_arc() -> Arc<WorldPhysics> {
    Arc::new(WorldPhysics::capture())
}

fn within_range(a: [f32; 3], b: [f32; 3], range: f32) -> bool {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz <= range * range
}

impl From<Vec<EntityPhysics>> for WorldPhysics {
    fn from(entities: Vec<EntityPhysics>) -> Self {
        Self {
            entities,
            explosions: Vec::new(),
            projectiles: Vec::new(),
        }
    }
}
