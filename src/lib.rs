//! Plugin principal: `DllMain`, hook de MinHook y motor del bucle temporal.
//!
//! Toda la lógica se ejecuta dentro del detour de `CGame::Process`, es decir,
//! en el hilo principal del juego. `DllMain` sólo crea un hilo de instalación.

mod demo_events;
mod hud_debug;
mod knowledge_system;
mod loop_manager;
mod physics_rewind;
mod rewind_engine;
mod sa_sdk;
mod schedule_engine;

use demo_events::{DemoEvents, CLUE_PUERTO, EVENT_NPC, EVENT_VEHICLE};
use hud_debug::{HudDebug, HudInput, HudSnapshot};
use knowledge_system::KnowledgeSystem;
use loop_manager::LoopManager;
use rewind_engine::{RewindEngine, Snapshot};
use sa_sdk as sdk;
use schedule_engine::{ScheduleEngine, ScheduledEvent, Transition};
use std::os::raw::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use winapi::um::winuser::{VK_F10, VK_F9};

const VK_R: i32 = 0x52;

/// Etiqueta visible en `timeloop_status.log` para confirmar qué build cargó.
const BUILD_TAG: &str = "v8-safe-pool-capture";

static ENGINE: OnceLock<Mutex<Engine>> = OnceLock::new();
static ORIGINAL_PROCESS: AtomicUsize = AtomicUsize::new(0);
static HOOK_INSTALLED: AtomicBool = AtomicBool::new(false);
static SHUTDOWN: AtomicBool = AtomicBool::new(false);

const DEFAULT_SPAWN: [f32; 3] = [2490.0, -1662.0, 13.3];

#[derive(Clone, Copy, Debug, PartialEq)]
enum FadePhase {
    Idle,
    Out(f32),
    In(f32),
}

#[derive(Debug)]
struct FadeState {
    phase: FadePhase,
    pending: bool,
}

impl Default for FadeState {
    fn default() -> Self {
        Self {
            phase: FadePhase::Idle,
            pending: false,
        }
    }
}

struct Engine {
    loop_manager: LoopManager,
    rewind: RewindEngine,
    schedule: ScheduleEngine,
    knowledge: KnowledgeSystem,
    hud: HudDebug,
    demo: DemoEvents,
    fade: FadeState,
    spawn_pos: [f32; 3],
    last_tick: Option<Instant>,
    last_action: String,
    tick_counter: u64,
    prev_r: bool,
    rewind_auto_remaining: f32,
    rewind_logged: bool,
    /// `true` mientras nosotros estamos dibujando el tinte de rebobinado, para
    /// no borrar un fundido del juego (F10/muerte) al salir del rewind.
    tint_active: bool,
}

impl Engine {
    fn new() -> Self {
        let spawn_pos = sdk::find_player_ped()
            .map(|p| sdk::entity_position(p))
            .unwrap_or(DEFAULT_SPAWN);

        let mut schedule = ScheduleEngine::new();
        schedule.add(ScheduledEvent::new(
            EVENT_VEHICLE,
            "Vehiculo objetivo",
            10.0,
            90.0,
            None,
        ));
        schedule.add(ScheduledEvent::new(
            EVENT_NPC,
            "Contacto en el puerto",
            20.0,
            60.0,
            Some(CLUE_PUERTO),
        ));

        let mut me = Self {
            loop_manager: LoopManager::new(),
            rewind: RewindEngine::new(),
            schedule,
            knowledge: KnowledgeSystem::with_default_path(),
            hud: HudDebug::new(),
            demo: DemoEvents::new(),
            fade: FadeState::default(),
            spawn_pos,
            last_tick: None,
            last_action: "Sistema listo".to_owned(),
            tick_counter: 0,
            prev_r: false,
            rewind_auto_remaining: 0.0,
            rewind_logged: false,
            tint_active: false,
        };

        // No se toca `CClock::ms_nMillisecondsPerGameMinute`: el reloj se
        // reescribe cada frame desde el hilo principal y así se evita que el
        // juego avance por su cuenta sin valores extremos.
        sdk::set_weather(0);
        sdk::set_game_clock(14, 0, 0);
        me.hud.log(&format!(
            "TIMELOOP iniciado | pistas guardadas: {}",
            me.knowledge.count()
        ));
        sdk::status_log(&format!(
            "Engine iniciado [{}] | pistas guardadas: {}",
            BUILD_TAG,
            me.knowledge.count()
        ));
        me
    }

    fn set_action(&mut self, text: impl Into<String>) {
        let mut s = text.into();
        if s.len() > 96 {
            s.truncate(93);
            s.push_str("...");
        }
        self.last_action = s;
    }

    fn request_reset(&mut self) {
        if self.fade.pending {
            return;
        }
        self.fade.pending = true;
        self.fade.phase = FadePhase::Out(0.18);
        sdk::camera_fade(false, 0.18);
        self.set_action("Reinicio del ciclo (fade out)");
        self.hud.log("Reiniciando ciclo...");
    }

    fn perform_reset(&mut self) {
        for tr in self.schedule.finish_all() {
            if let Transition::End(id) = tr {
                self.demo.on_end(id);
            }
        }
        self.demo.cleanup();
        sdk::teleport_player(self.spawn_pos);
        sdk::set_weather(0);
        self.loop_manager.reset();
        sdk::set_game_clock(14, 0, 0);
        self.schedule.reset();
        self.rewind.clear();
        self.rewind_auto_remaining = 0.0;
        self.rewind_logged = false;
        let cycle = self.knowledge.next_cycle();
        self.fade.pending = false;
        self.set_action(format!("Ciclo {} comienza en el spawn", cycle));
        self.hud.log(format!("Ciclo {} iniciado", cycle));
        sdk::status_log(&format!("Ciclo {} iniciado en el spawn", cycle));
    }

    fn update_fade(&mut self, dt: f32) {
        let phase = self.fade.phase;
        match phase {
            FadePhase::Out(remaining) => {
                let remaining = remaining - dt;
                if remaining <= 0.0 {
                    self.fade.phase = FadePhase::Idle;
                    self.perform_reset();
                    self.fade.phase = FadePhase::In(0.25);
                    sdk::camera_fade(true, 0.25);
                } else {
                    self.fade.phase = FadePhase::Out(remaining);
                }
            }
            FadePhase::In(remaining) => {
                let remaining = remaining - dt;
                if remaining <= 0.0 {
                    self.fade.phase = FadePhase::Idle;
                } else {
                    self.fade.phase = FadePhase::In(remaining);
                }
            }
            FadePhase::Idle => {}
        }
    }

    fn handle_transitions(&mut self, transitions: Vec<Transition>, dt: f32, pos: [f32; 3]) {
        for tr in transitions {
            match tr {
                Transition::Start(id) => {
                    let title = self
                        .schedule
                        .event(id)
                        .map(|e| e.title.to_owned())
                        .unwrap_or_else(|| "evento".to_owned());
                    sdk::status_log(&format!(
                        "Evento INICIO id={} '{}' t={:.1}s",
                        id,
                        title,
                        self.loop_manager.elapsed()
                    ));
                    let result = self.demo.on_start(id, pos);
                    if let Some(msg) = result.message {
                        self.set_action(msg);
                        self.hud.log(self.last_action.clone());
                    }
                    self.hud.log(format!("INICIO: {}", title));
                }
                Transition::Update(id) => {
                    let result = self.demo.on_update(id, dt, pos);
                    if result.clue_unlocked
                        && self.knowledge.unlock(
                            CLUE_PUERTO,
                            "Codigo del puerto",
                            "El contacto revela el codigo de acceso de la grua.",
                            self.loop_manager.elapsed(),
                        )
                    {
                        self.hud.log("PISTA desbloqueada: clue_puerto_codigo");
                        sdk::status_log("PISTA desbloqueada: clue_puerto_codigo");
                    }
                    if let Some(msg) = result.message {
                        self.set_action(msg);
                        self.hud.log(self.last_action.clone());
                    }
                }
                Transition::End(id) => {
                    sdk::status_log(&format!(
                        "Evento FIN id={} t={:.1}s",
                        id,
                        self.loop_manager.elapsed()
                    ));
                    self.demo.on_end(id);
                    self.set_action("Evento finalizado y entidades liberadas");
                    self.hud.log(self.last_action.clone());
                }
            }
        }
    }

    fn tick(&mut self) {
        let now = Instant::now();
        let dt = self
            .last_tick
            .map(|t| (now - t).as_secs_f32())
            .unwrap_or(1.0 / 60.0)
            .clamp(0.0, 0.1);
        self.last_tick = Some(now);
        self.tick_counter += 1;
        if self.tick_counter == 1 {
            sdk::status_log(&format!(
                "Primer tick del motor OK | reloj {}",
                self.loop_manager.hud_clock()
            ));
        }

        let ped = sdk::find_player_ped();
        let pos = ped.map(sdk::entity_position).unwrap_or(self.spawn_pos);
        let vel = ped.map(sdk::entity_velocity).unwrap_or([0.0; 3]);
        let health = sdk::player_health();

        let key_r = sdk::key_down(VK_R);
        let key_f9 = sdk::key_down(VK_F9);
        let key_f10 = sdk::key_down(VK_F10);
        if key_r && !self.prev_r && !self.rewind.is_empty() {
            self.rewind_auto_remaining =
                RewindEngine::WINDOW / RewindEngine::REWIND_SPEED;
        }
        self.prev_r = key_r;

        match self.hud.tick(dt, key_f9, key_f10) {
            HudInput::ToggleOverlay => {}
            HudInput::CycleScale(scale) => {
                self.loop_manager.set_time_scale(scale);
                self.set_action(format!("Escala de tiempo x{}", scale as u32));
                self.hud.log(self.last_action.clone());
            }
            HudInput::ForceReset => self.request_reset(),
            HudInput::None => {}
        }

        let snapshot = Snapshot {
            player_pos: pos,
            player_vel: vel,
            player_health: health,
            vehicle: self.demo.vehicle_snapshot(),
            npc: self.demo.npc_snapshot(),
            vehicle_delivered: self.demo.vehicle_delivered(),
            npc_contacted: self.demo.npc_contacted(),
            clock_sec: self.loop_manager.elapsed(),
            weather: sdk::current_weather(),
            tick: self.tick_counter,
            world: physics_rewind::capture_arc(),
        };

        // Si el buffer se agotó durante la ráfaga, se corta aquí para que el
        // reloj y el scheduler vuelvan a avanzar en cuanto no quede historia.
        if self.rewind_auto_remaining > 0.0 && self.rewind.is_empty() {
            self.rewind_auto_remaining = 0.0;
        }
        let rewind_requested =
            (key_r || self.rewind_auto_remaining > 0.0) && !self.fade.pending;
        let rewound = if let Some(old) = self.rewind.tick(dt, snapshot, rewind_requested) {
            // Primero el mundo completo: vehículos y peds del tráfico, con
            // matrix, velocidad lineal/angular, fuerzas y salud.
            let restore = old.world.restore();
            if let Some(p) = ped {
                sdk::set_entity_position(p, old.player_pos);
                sdk::set_entity_velocity(p, old.player_vel);
                sdk::set_player_health(old.player_health);
            }
            self.demo.rewind_to(
                old.vehicle,
                old.npc,
                old.player_pos,
                old.vehicle_delivered,
                old.npc_contacted,
            );
            // El reloj y los eventos vuelven al instante del snapshot; sin
            // esto el coche del demo seguiría avanzando hacia la entrega.
            self.loop_manager.rewind_to(old.clock_sec);
            self.schedule.seek(old.clock_sec);
            sdk::set_weather(old.weather);
            if !self.rewind_logged {
                sdk::status_log(&format!(
                    "REWIND INICIO | t={:.1}s | snapshot {} entidades | restauradas {} | recreadas {} | explosions {} | balas {} | pos {:.1},{:.1},{:.1} -> {:.1},{:.1},{:.1}",
                    old.clock_sec,
                    old.world.len(),
                    restore.restored,
                    restore.respawned,
                    restore.explosions,
                    restore.projectiles,
                    pos[0], pos[1], pos[2],
                    old.player_pos[0], old.player_pos[1], old.player_pos[2]
                ));
                self.hud.log(format!(
                    "REWIND INICIO | {} entidades",
                    restore.restored
                ));
                self.rewind_logged = true;
            }
            self.set_action(format!(
                "Rebobinando t{} | {} entidades",
                old.tick, restore.restored
            ));
            true
        } else {
            false
        };
        if rewind_requested && self.rewind_auto_remaining > 0.0 {
            self.rewind_auto_remaining = (self.rewind_auto_remaining - dt).max(0.0);
        }
        let rewind_active = rewound || self.rewind.is_active();

        // Feedback visual: tintamos la pantalla mientras se reproduce el
        // rewind. Se escribe después de Process, así que DoFade lo dibuja en
        // el render de este frame sin tocar CFont.
        if rewind_active {
            let pulse = if (self.tick_counter / 4) % 2 == 0 { 60 } else { 85 };
            sdk::set_screen_tint(25, 165, 210, pulse);
            self.tint_active = true;
        } else if self.tint_active {
            sdk::clear_screen_tint();
            self.tint_active = false;
        }

        if !rewind_active && self.rewind_logged {
            sdk::status_log(&format!(
                "REWIND FIN | reloj {:.1}s | buffer restante {:.1}s | pos {:.1},{:.1},{:.1}",
                self.loop_manager.elapsed(),
                self.rewind.buffered_seconds(),
                pos[0], pos[1], pos[2]
            ));
            self.rewind_logged = false;
        }

        self.loop_manager.set_frozen(rewind_active);
        let expired = if rewind_active {
            false
        } else {
            self.loop_manager.tick(dt)
        };
        let dead = !rewind_active && health <= 0.0;
        if expired || dead {
            self.set_action(if dead {
                "Jugador caido: reiniciando"
            } else {
                "30:00 alcanzado: reiniciando"
            });
            self.request_reset();
        }

        if !self.fade.pending && !rewind_active {
            let transitions = self.schedule.tick(self.loop_manager.elapsed(), expired);
            self.handle_transitions(transitions, dt, pos);
        }
        self.update_fade(dt);

        let (h, m, s) = self.loop_manager.game_clock();
        sdk::set_game_clock(h, m, s);

        let state = if rewind_active {
            "REWIND"
        } else if self.fade.pending {
            "RESET"
        } else if self.loop_manager.is_finished() {
            "END"
        } else {
            "RUN"
        };

        let hud_snapshot = HudSnapshot {
            clock: self.loop_manager.hud_clock(),
            state,
            scale: self.loop_manager.time_scale(),
            cycle: self.loop_manager.cycle(),
            buffer_sec: self.rewind.buffered_seconds(),
        };
        self.hud.draw(&hud_snapshot);
    }
}

extern "system" fn installer_thread(_param: *mut c_void) -> u32 {
    for _ in 0..50 {
        if sdk::game_module_ready() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    std::thread::sleep(Duration::from_millis(300));

    match sdk::install_process_hook(game_process_detour) {
        Ok(original) => {
            ORIGINAL_PROCESS.store(original, Ordering::SeqCst);
            HOOK_INSTALLED.store(true, Ordering::SeqCst);
            sdk::status_log("Hook de CGame::Process instalado en 0x53BEE0");
        }
        Err(()) => {
            sdk::status_log("ERROR: no se pudo instalar el hook de MinHook");
        }
    }
    0
}

extern "C" fn game_process_detour() {
    // Se llama al original primero: así el motor lee el estado ya actualizado
    // del frame y los textos de CFont se encolan para el render de este frame.
    sdk::call_game_process(ORIGINAL_PROCESS.load(Ordering::SeqCst));
    if SHUTDOWN.load(Ordering::Relaxed) {
        return;
    }
    let engine = ENGINE.get_or_init(|| Mutex::new(Engine::new()));
    if let Ok(mut guard) = engine.try_lock() {
        guard.tick();
    }
}

#[no_mangle]
pub extern "system" fn DllMain(
    _instance: *mut c_void,
    reason: u32,
    _reserved: *mut c_void,
) -> i32 {
    const DLL_PROCESS_DETACH: u32 = 0;
    const DLL_PROCESS_ATTACH: u32 = 1;

    if reason == DLL_PROCESS_ATTACH {
        SHUTDOWN.store(false, Ordering::SeqCst);
        if !sdk::spawn_installer_thread(installer_thread) {
            sdk::status_log("ERROR: CreateThread falló");
        }
    } else if reason == DLL_PROCESS_DETACH {
        SHUTDOWN.store(true, Ordering::SeqCst);
    }
    1
}
