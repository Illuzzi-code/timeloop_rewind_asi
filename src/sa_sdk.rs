//! ÚNICO módulo `unsafe` del plugin.
//!
//! Direcciones y offsets verificados para **GTA: San Andreas PC v1.0 US x86**
//! contra `gta-reversed` y `plugin-sdk`. Todas las funciones del juego que se
//! llaman aquí son `__cdecl`, salvo los métodos `__thiscall`, para los que se
//! usan los shims asm de abajo (Rust no expone ABI `thiscall`).

#![allow(dead_code)]

use core::arch::asm;
use minhook::MinHook;
use std::ffi::c_char;
use std::fs::OpenOptions;
use std::io::Write;
use std::os::raw::c_void;

extern "system" {
    fn OutputDebugStringA(lp_output_string: *const c_char);
    fn GetAsyncKeyState(virtual_key: i32) -> i16;
    fn GetModuleHandleA(module_name: *const c_char) -> *mut c_void;
    fn CreateThread(
        attributes: *mut c_void,
        stack_size: usize,
        start_routine: Option<extern "system" fn(*mut c_void) -> u32>,
        parameter: *mut c_void,
        creation_flags: u32,
        thread_id: *mut u32,
    ) -> *mut c_void;
    fn CloseHandle(handle: *mut c_void) -> i32;
    fn VirtualQuery(
        address: *const c_void,
        buffer: *mut MemoryBasicInformation,
        length: usize,
    ) -> usize;
}

/// Estructura Win32 de 28 bytes en x86, usada para validar que un puntero leído
/// del juego apunta a memoria confirmada y legible antes de dereferenciarlo.
#[repr(C)]
#[derive(Default)]
struct MemoryBasicInformation {
    base_address: *mut c_void,
    allocation_base: *mut c_void,
    allocation_protect: u32,
    region_size: usize,
    state: u32,
    protect: u32,
    region_type: u32,
}

const MEM_COMMIT: u32 = 0x1000;
const PAGE_GUARD: u32 = 0x100;
const PAGE_NOACCESS: u32 = 0x01;

/// `true` si el rango `[ptr, ptr + len)` está en regiones confirmadas y legibles.
/// Evita `0xC0000005` cuando un slot del pool contiene un puntero basura.
fn memory_readable(ptr: *const c_void, len: usize) -> bool {
    if ptr.is_null() || len == 0 {
        return false;
    }
    let mut address = ptr as usize;
    let end = match address.checked_add(len) {
        Some(v) => v,
        None => return false,
    };
    let mut info = MemoryBasicInformation::default();
    let size = core::mem::size_of::<MemoryBasicInformation>();
    while address < end {
        let returned = unsafe {
            VirtualQuery(
                address as *const c_void,
                &mut info,
                size,
            )
        };
        if returned != size || info.state != MEM_COMMIT {
            return false;
        }
        let protect = info.protect;
        if protect == 0 || (protect & PAGE_NOACCESS) != 0 || (protect & PAGE_GUARD) != 0 {
            return false;
        }
        let region_start = info.base_address as usize;
        let region_end = match region_start.checked_add(info.region_size) {
            Some(v) => v,
            None => return false,
        };
        if region_start > address || region_end <= address {
            return false;
        }
        address = region_end;
    }
    true
}

/// Los punteros válidos del juego están por encima de la zona reservada por
/// Windows y son alineados a 4 bytes; valores como `0xFFFFFFFF` o `0xCDCDCDCD`
/// son basura de pools sin inicializar y nunca deben dereferenciarse.
fn plausible_ptr(ptr: usize) -> bool {
    ptr >= 0x10000
        && ptr < 0x7FFF_FFFF
        && ptr & 3 == 0
        && ptr != 0xFFFF_FFFF
        && ptr != 0xCDCD_CDCD
        && ptr != 0xDEDE_DEDE
        && ptr != 0xFEEE_FEEE
}

/// Entidad de pool utilizable: memoria legible y vtable también legible.
fn valid_entity_ptr(ptr: *mut u8) -> bool {
    if !plausible_ptr(ptr as usize) || !memory_readable(ptr as *const c_void, 0x90) {
        return false;
    }
    let vtable = unsafe { (ptr as *const *const usize).read_unaligned() };
    if !plausible_ptr(vtable as usize) || !memory_readable(vtable as *const c_void, 0x18) {
        return false;
    }
    // `CEntity::m_pReferences` (+0x24): si está corrompida, el juego crashea en
    // `ResolveReferences()` al borrar la entidad. No restauramos sobre ella.
    let references = unsafe { (ptr.add(0x24) as *const *const usize).read_unaligned() };
    references.is_null()
        || (plausible_ptr(references as usize)
            && memory_readable(references as *const c_void, 0x08))
}

/// `CPlaceable::m_matrix` (entity+0x14) puede contener `0xFFFFFFFF` en slots
/// recién liberados o entidades sin rwObject; antes de leer/escribir su matrix
/// hay que comprobar que apunta a una `CMatrixLink` real (0x48 bytes útiles).
fn valid_matrix_ptr(ptr: *const u8) -> bool {
    plausible_ptr(ptr as usize) && memory_readable(ptr as *const c_void, 0x50)
}

/// Lee `entity+0x14` y devuelve la matrix sólo si es un `CMatrixLink` real.
/// Además de la memoria legible se comprueba `m_pOwner == entity` (offset
/// 0x48): una matrix libre/reutilizada puede estar en memoria válida pero ya
/// pertenecer a otra entidad, y escribir en ella corrompe su reference list.
fn entity_matrix(ptr: *mut u8) -> Option<*mut u8> {
    let matrix = unsafe { (ptr.add(0x14) as *const *mut u8).read_unaligned() };
    if !valid_matrix_ptr(matrix) {
        return None;
    }
    let owner = unsafe { (matrix.add(0x48) as *const *mut u8).read_unaligned() };
    if owner == ptr {
        Some(matrix)
    } else {
        None
    }
}

/// Instala el hook de `CGame::Process` y devuelve el trampoline original.
pub fn install_process_hook(detour: extern "C" fn()) -> Result<usize, ()> {
    unsafe {
        let detour_ptr = std::mem::transmute::<extern "C" fn(), *mut c_void>(detour);
        let original = MinHook::create_hook(ADDR_GAME_PROCESS as *mut c_void, detour_ptr)
            .map_err(|_| ())?;
        MinHook::enable_all_hooks().map_err(|_| ())?;
        Ok(original as usize)
    }
}

/// Llama al `CGame::Process` original mediante el trampoline de MinHook.
pub fn call_game_process(original: usize) {
    if original == 0 {
        return;
    }
    unsafe {
        let f: unsafe extern "C" fn() = std::mem::transmute(original);
        f();
    }
}

/// `true` cuando gta_sa.exe ya está mapeado en el proceso.
/// El ejecutable real usa guion bajo (`gta_sa.exe`), no guion (`gta-sa.exe`).
pub fn game_module_ready() -> bool {
    let name = b"gta_sa.exe\0";
    unsafe { !GetModuleHandleA(name.as_ptr() as *const c_char).is_null() }
}

/// Escribe una línea en `timeloop_status.log` para verificar el arranque del
/// plugin sin necesidad de DebugView. Se usa sólo en eventos puntuales.
pub fn status_log(line: &str) {
    if let Ok(mut f) = OpenOptions::new()
        .create(true)
        .append(true)
        .open("timeloop_status.log")
    {
        let _ = writeln!(f, "{}", line);
    }
    debug_print(&format!("[timeloop] {}", line));
}

/// Crea el hilo de arranque desde `DllMain` con la API de Win32 directamente
/// (evita hacer trabajo de Rust bajo el loader lock).
pub fn spawn_installer_thread(routine: extern "system" fn(*mut c_void) -> u32) -> bool {
    unsafe {
        let handle = CreateThread(
            std::ptr::null_mut(),
            0,
            Some(routine),
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
        );
        if handle.is_null() {
            false
        } else {
            CloseHandle(handle);
            true
        }
    }
}

/// Estado de una tecla virtual (GetAsyncKeyState).
pub fn key_down(virtual_key: i32) -> bool {
    unsafe { (GetAsyncKeyState(virtual_key) as u16 & 0x8000) != 0 }
}

// ---------------------------------------------------------------------------
// Direcciones (GTA SA 1.0 US)
// ---------------------------------------------------------------------------
pub const ADDR_GAME_PROCESS: usize = 0x53BEE0; // void CGame::Process()
pub const ADDR_FIND_PLAYER_PED: usize = 0x56E210; // CPed* FindPlayerPed(int32 playerId = -1)
pub const ADDR_WORLD_ADD: usize = 0x563220; // void CWorld::Add(CEntity*)
pub const ADDR_WORLD_REMOVE: usize = 0x563280; // void CWorld::Remove(CEntity*)

pub const ADDR_STREAMING_REQUEST_MODEL: usize = 0x4087E0; // void RequestModel(int32, int32)
// `HasModelLoaded` está inlined en el binario: se lee ms_aInfoForModel desde
// la referencia que plugin-sdk documenta en 0x408B25 (limit adjusters).
pub const ADDR_STREAMING_INFO_PTR_REF: usize = 0x408B25;
pub const ADDR_STREAMING_SET_DELETABLE: usize = 0x409C10; // void SetModelIsDeletable(int32)
pub const ADDR_STREAMING_LOAD_ALL: usize = 0x40EA10; // void LoadAllRequestedModels(bool)

pub const ADDR_PED_NEW: usize = 0x5E4720; // void* CPed::operator new(unsigned)
pub const ADDR_PED_DELETE: usize = 0x5E4760; // void CPed::operator delete(void*)
pub const ADDR_CIVILIAN_PED_CTOR: usize = 0x5DDB70; // void CCivilianPed::CCivilianPed(ePedType, uint32)
pub const ADDR_VEHICLE_NEW: usize = 0x6E2D50; // void* CVehicle::operator new(unsigned)
pub const ADDR_VEHICLE_DELETE: usize = 0x6E2D90; // void CVehicle::operator delete(void*)
pub const ADDR_AUTOMOBILE_CTOR: usize = 0x6B0A90; // void CAutomobile::CAutomobile(int32, uint8, bool)
pub const ADDR_PLACEABLE_SET_POSN: usize = 0x420B80; // void CPlaceable::SetPosn(float, float, float)

// Creación/borrado de alto nivel (idéntico a lo que usan los scripts del juego).
pub const ADDR_CARCTRL_CREATE_CAR_FOR_SCRIPT: usize = 0x431F80; // CVehicle* CCarCtrl::CreateCarForScript(int32, CVector, bool)
pub const ADDR_CPOPULATION_ADD_PED: usize = 0x612710; // CPed* CPopulation::AddPed(ePedType, eModelID, const CVector&, bool)
pub const ADDR_CPOPULATION_REMOVE_PED: usize = 0x610F20; // void CPopulation::RemovePed(CPed*)

// Pools del mundo (verificados en el binario 1.0 US).
// `GetVehiclePool` = 0x404560 → `*(0xB74494)`; `GetPedPool` = 0x404550 →
// `*(0xB74490)`. CPool: +0x00 objetos, +0x04 flags (1 byte/slot, bit 7 =
// libre), +0x08 capacidad. Stride: `imul ..., 0xA18` en CVehicle::operator new
// y `imul ..., 0x7C4` en CPedPool::GetAtRef (0x404910).
pub const ADDR_GET_VEHICLE_POOL: usize = 0x404560;
pub const ADDR_GET_PED_POOL: usize = 0x404550;
pub const ADDR_GET_OBJECT_POOL: usize = 0x404570; // CObjectPool* GetObjectPool()
pub const VEHICLE_POOL_STRIDE: usize = 0xA18;
pub const PED_POOL_STRIDE: usize = 0x7C4;
pub const OBJECT_POOL_STRIDE: usize = 0x17C; // sizeof(CObject), gta-reversed

// Offsets de física (CEntity 0x38, CPhysical 0x138, CVehicle 0x5A0, CPed 0x79C).
pub const OFF_HEALTH_VEHICLE: usize = 0x4C0;
pub const OFF_HEALTH_PED: usize = 0x540;

pub const ADDR_FONT_SET_SCALE: usize = 0x719380; // void CFont::SetScale(float, float)
pub const ADDR_FONT_SET_COLOR: usize = 0x719430; // void CFont::SetColor(CRGBA)
pub const ADDR_FONT_INIT_PER_FRAME: usize = 0x719800; // void CFont::InitPerFrame()
pub const ADDR_FONT_PRINT_STRING: usize = 0x71A700; // void CFont::PrintString(float, float, const char*)

pub const ADDR_CAMERA_FADE: usize = 0x50AC20; // void CCamera::Fade(float, short)
pub const ADDR_THE_CAMERA: usize = 0xB6F028; // CCamera TheCamera

// Arrays globales de efectos (gta-reversed/Explosion.h y ProjectileInfo.h).
// Se rebobinan sus timers/posiciones para que una explosion o una bala en
// vuelo vuelva a su instante anterior en lugar de seguir hacia delante.
pub const ADDR_EXPLOSIONS: usize = 0xC88950; // std::array<CExplosion, 16>
pub const EXPLOSION_COUNT: usize = 16;
pub const EXPLOSION_STRIDE: usize = 0x7C;
pub const ADDR_PROJECTILE_INFOS: usize = 0xC891A8; // gaProjectileInfo[32]
pub const PROJECTILE_INFO_COUNT: usize = 32;
pub const PROJECTILE_INFO_STRIDE: usize = 0x24;
pub const ADDR_PROJECTILE_OBJECTS: usize = 0xC89110; // CProjectile*[32]

// CDraw::Fade* (gta-reversed/source/game_sa/Draw.h). `DoFade()` dibuja un
// rectangulo a pantalla completa con estos valores justo antes del render.
// Escribirlos despues de `CGame::Process` (donde corre nuestro detour) permite
// teñir la pantalla sin tocar la cola de CFont ni llamar a InitPerFrame.
pub const ADDR_FADE_RED: usize = 0xC3EFA8;
pub const ADDR_FADE_GREEN: usize = 0xC3EFA9;
pub const ADDR_FADE_BLUE: usize = 0xC3EFAA;
pub const ADDR_FADE_VALUE: usize = 0xC3EFAB;

// CClock (gta-reversed/source/game_sa/Clock.h)
pub const ADDR_CLOCK_SECONDS: usize = 0xB70150; // uint16
pub const ADDR_CLOCK_MINUTES: usize = 0xB70152; // uint8
pub const ADDR_CLOCK_HOURS: usize = 0xB70153; // uint8
pub const ADDR_CLOCK_MS_PER_MINUTE: usize = 0xB7015C; // uint32

// CWeather (gta-reversed/source/game_sa/Weather.h)
pub const ADDR_WEATHER_FORCED: usize = 0xC81318; // int16
pub const ADDR_WEATHER_NEW: usize = 0xC8131C; // int16
pub const ADDR_WEATHER_OLD: usize = 0xC81320; // int16

// Flags de streaming (StreamingInfo.h)
pub const STREAMING_MISSION_REQUIRED: i32 = 0x4;
pub const STREAMING_KEEP_IN_MEMORY: i32 = 0x8;
pub const STREAMING_MISSION_FLAGS: i32 = STREAMING_MISSION_REQUIRED | STREAMING_KEEP_IN_MEMORY;

// Tipos de entidad usados por el demo (gta-reversed: ePedType / eVehicleCreatedBy)
//
// ePedType: PLAYER1=0, PLAYER2=1, PLAYER_NETWORK=2, PLAYER_UNUSED=3,
// CIVMALE=4, CIVFEMALE=5, COP=6 ... Usar 1 (PLAYER2) hace que AddPed no
// construya ningun ped y luego llame a `ped->SetPosn` sobre NULL, que es el
// access violation en 0x6129E1 (+0x2d1) leyendo [0x14].
pub const PED_TYPE_CIVMALE: u32 = 4;
pub const VEHICLE_CREATED_BY_MISSION: u32 = 2;
pub const MODEL_INFERNUS: i32 = 401;
pub const MODEL_MALE01: i32 = 7;

// ---------------------------------------------------------------------------
// Shims para funciones miembro __thiscall de MSVC x86
// ---------------------------------------------------------------------------
// En x86 MSVC, `__thiscall` pasa `this` en ECX y el resto de argumentos en la
// pila (de derecha a izquierda), pero **el destinatario limpia la pila** (como
// `__stdcall`). Por eso NO se hace `add esp, N` tras el `call`: el `ret N` del
// juego ya restaura la pila y añadirlo la corrompería.
//
// `clobber_abi("C")` marca EAX/ECX/EDX, los XMM, la memoria y los flags como
// modificados por la llamada; sin ello LLVM podría mantener valores vivos en
// registros volátiles y el juego los destruiría. La dirección va en EBX
// (callee-saved) para que `mov ecx, this` no la sobrescriba.

#[inline(never)]
unsafe fn thiscall0(addr: usize, this: *mut c_void) {
    asm!(
        "mov ecx, {this}",
        "call ebx",
        this = in(reg) this,
        in("ebx") addr,
        clobber_abi("C"),
    );
}

#[inline(never)]
unsafe fn thiscall1(addr: usize, this: *mut c_void, a: u32) {
    asm!(
        "push {a}",
        "mov ecx, {this}",
        "call ebx",
        a = in(reg) a,
        this = in(reg) this,
        in("ebx") addr,
        clobber_abi("C"),
    );
}

#[inline(never)]
unsafe fn thiscall2(addr: usize, this: *mut c_void, a: u32, b: u32) {
    asm!(
        "push {b}",
        "push {a}",
        "mov ecx, {this}",
        "call ebx",
        a = in(reg) a,
        b = in(reg) b,
        this = in(reg) this,
        in("ebx") addr,
        clobber_abi("C"),
    );
}

#[inline(never)]
unsafe fn thiscall3(addr: usize, this: *mut c_void, a: u32, b: u32, c: u32) {
    asm!(
        "push {c}",
        "push {b}",
        "push {a}",
        "mov ecx, {this}",
        "call ebx",
        a = in(reg) a,
        b = in(reg) b,
        c = in(reg) c,
        this = in(reg) this,
        in("ebx") addr,
        clobber_abi("C"),
    );
}

#[inline(always)]
unsafe fn cdecl0(addr: usize) {
    let f: unsafe extern "C" fn() = std::mem::transmute(addr);
    f();
}

#[inline(always)]
unsafe fn cdecl0_ret<T>(addr: usize) -> T {
    let f: unsafe extern "C" fn() -> T = std::mem::transmute(addr);
    f()
}

#[inline(always)]
unsafe fn cdecl1(addr: usize, a: u32) {
    let f: unsafe extern "C" fn(u32) = std::mem::transmute(addr);
    f(a);
}

#[inline(always)]
unsafe fn cdecl2(addr: usize, a: u32, b: u32) {
    let f: unsafe extern "C" fn(u32, u32) = std::mem::transmute(addr);
    f(a, b);
}

#[inline(always)]
unsafe fn cdecl1_ret<T>(addr: usize, a: u32) -> T {
    let f: unsafe extern "C" fn(u32) -> T = std::mem::transmute(addr);
    f(a)
}

#[inline(always)]
unsafe fn cdecl4_ret<T>(addr: usize, a: u32, b: u32, c: u32, d: u32) -> T {
    let f: unsafe extern "C" fn(u32, u32, u32, u32) -> T = std::mem::transmute(addr);
    f(a, b, c, d)
}

/// `CCarCtrl::CreateCarForScript(int32 model, CVector pos, bool cleanup)`.
///
/// `CVector` (12 bytes) se pasa **por valor** en la pila. En i686 MSVC el orden
/// de empuje es de derecha a izquierda: `cleanup`, `pos.z`, `pos.y`, `pos.x`,
/// `model`. El llamador limpia 20 bytes (`cdecl`). Se construye el marco a mano
/// para no depender de cómo baje Rust un agregado por valor.
#[inline(never)]
unsafe fn cdecl_model_vec3(addr: usize, model: u32, pos: [f32; 3], flag: u32) -> *mut c_void {
    let ret: *mut c_void;
    asm!(
        "push {flag}",
        "push {z}",
        "push {y}",
        "push {x}",
        "push {model}",
        "call ebx",
        "add esp, 20",
        flag = in(reg) flag,
        z = in(reg) pos[2].to_bits(),
        y = in(reg) pos[1].to_bits(),
        x = in(reg) pos[0].to_bits(),
        model = in(reg) model,
        in("ebx") addr,
        lateout("eax") ret,
        lateout("ecx") _,
        lateout("edx") _,
        lateout("xmm0") _,
        lateout("xmm1") _,
        lateout("xmm2") _,
        lateout("xmm3") _,
        lateout("xmm4") _,
        lateout("xmm5") _,
        lateout("xmm6") _,
        lateout("xmm7") _,
    );
    ret
}

// ---------------------------------------------------------------------------
// Estructuras mínimas
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CVector {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl CVector {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn as_array(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }
}

/// Estado físico mínimo de una entidad del mundo, suficiente para que un
/// rebobinado restaure también la física (no sólo la posición del jugador).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EntityPhysics {
    pub ptr: usize,
    pub kind: EntityKind,
    pub model: i32,
    /// Posición efectiva (la de la matrix cuando existe).
    pub pos: [f32; 3],
    /// Posición guardada en `m_placement`, que `SetPosn` no siempre actualiza.
    pub placement_pos: [f32; 3],
    pub heading: f32,
    /// Base de la matrix (sin tocar los campos `flags`/`type` de RwMatrix).
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub forward: [f32; 3],
    /// `CPhysical::m_vecMoveSpeed` (+0x44).
    pub velocity: [f32; 3],
    /// `CPhysical::m_vecTurnSpeed` (+0x50): velocidad angular real.
    pub turn_speed: [f32; 3],
    pub friction_move: [f32; 3],
    pub friction_turn: [f32; 3],
    pub force: [f32; 3],
    pub torque: [f32; 3],
    pub health: f32,
}

/// Estado de una explosion activa (`CExplosion`, 0x7C bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ExplosionSnapshot {
    pub index: usize,
    pub kind: i32,
    pub pos: [f32; 3],
    pub radius: f32,
    pub propagation: f32,
    pub expire_time: f32,
    pub damage: f32,
    pub active_counter: u8,
    pub make_sound: bool,
    pub created_time: f32,
    pub particles_expire: u32,
    pub visible_distance: f32,
    pub ground_z: f32,
    pub fuel_timer: i32,
    pub fuel_dirs: [[f32; 3]; 3],
    pub fuel_offsets: [f32; 3],
    pub fuel_speeds: [f32; 3],
}

/// Estado de un proyectil activo (`CProjectileInfo`, 0x24 bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ProjectileSnapshot {
    pub index: usize,
    pub weapon: u32,
    pub destroy_time: i32,
    pub active: bool,
    pub last_pos: [f32; 3],
    /// Objeto `CProjectile*` asociado; se usa sólo para saber si sigue vivo.
    pub object_ptr: usize,
}

/// `CSimpleTransform`: posición (0x0) + heading (0xC), tamaño 0x10.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CSimpleTransform {
    pub pos: CVector,
    pub heading: f32,
}

/// `CMatrix`: right(0x0), up(0x10), at(0x20), pos(0x30).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CMatrix {
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub at: [f32; 3],
    pub pos: [f32; 3],
}

/// `CPed` hasta el campo de vida (0x540). `sizeof(CPed) == 0x79C`.
#[repr(C)]
pub struct CPed {
    pub vftable: *mut c_void, // 0x00
    pub placement: CSimpleTransform, // 0x04
    pub matrix: *mut c_void, // 0x14
    _entity: [u8; 0x20],     // 0x18 .. 0x38
    _physical: [u8; 0x100],  // 0x38 .. 0x138
    _ped_head: [u8; 0x408],  // 0x138 .. 0x540
    pub health: f32,         // 0x540
    pub max_health: f32,     // 0x544
    pub armour: f32,         // 0x548
    _ped_tail: [u8; 0x250],  // 0x54C .. 0x79C
}

/// `CVehicle` hasta el inicio de campos específicos de vehículo (0x590).
#[repr(C)]
pub struct CVehicle {
    pub vftable: *mut c_void,
    pub placement: CSimpleTransform,
    pub matrix: *mut c_void,
    _rest: [u8; 0x578],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EntityKind {
    #[default]
    Vehicle,
    Ped,
    Object,
}

#[derive(Clone, Copy, Debug)]
pub struct EntityHandle {
    /// Dirección como entero para que el handle sea `Send + Sync`.
    pub ptr: usize,
    pub kind: EntityKind,
    pub model: i32,
}

impl EntityHandle {
    pub fn is_null(&self) -> bool {
        self.ptr == 0
    }
}

pub fn handle_position(handle: EntityHandle) -> [f32; 3] {
    entity_position(handle.ptr as *mut c_void)
}

pub fn handle_set_position(handle: EntityHandle, pos: [f32; 3]) {
    set_entity_position(handle.ptr as *mut c_void, pos);
}

pub fn handle_set_velocity(handle: EntityHandle, vel: [f32; 3]) {
    set_entity_velocity(handle.ptr as *mut c_void, vel);
}

pub fn handle_velocity(handle: EntityHandle) -> [f32; 3] {
    entity_velocity(handle.ptr as *mut c_void)
}

/// `true` si el slot sigue asignado y todavía contiene el mismo modelo.
pub fn handle_alive(handle: EntityHandle) -> bool {
    live_entity_models()
        .get(&handle.ptr)
        .map(|model| *model == handle.model)
        .unwrap_or(false)
}

/// Busca una entidad viva por modelo y posición aproximada. Se usa después de
/// restaurar un snapshot para reenlazar los handles del demo con la entidad
/// que el motor ya recolocó, en vez de crear una segunda copia.
pub fn find_entity_by_model_near(
    kind: EntityKind,
    model: i32,
    pos: [f32; 3],
    tolerance: f32,
) -> Option<EntityHandle> {
    let (get_pool, stride) = match kind {
        EntityKind::Vehicle => (ADDR_GET_VEHICLE_POOL, VEHICLE_POOL_STRIDE),
        EntityKind::Ped => (ADDR_GET_PED_POOL, PED_POOL_STRIDE),
        EntityKind::Object => (ADDR_GET_OBJECT_POOL, OBJECT_POOL_STRIDE),
    };
    let tol2 = tolerance.max(0.0) * tolerance.max(0.0);
    unsafe {
        for ptr in pool_slots(get_pool, stride) {
            if (ptr.add(0x22) as *const u16).read_unaligned() as i32 != model {
                continue;
            }
            let p = entity_position(ptr as *mut c_void);
            let d = [p[0] - pos[0], p[1] - pos[1], p[2] - pos[2]];
            if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= tol2 {
                return Some(EntityHandle {
                    ptr: ptr as usize,
                    kind,
                    model,
                });
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Captura/restauración de la física del mundo (vehículos y peds)
// ---------------------------------------------------------------------------

/// Slots ocupados de un `CPool`. Sólo se leen los campos verificados en el
/// binario; la lectura de flags y objetos se hace con `read_unaligned`.
unsafe fn pool_slots(get_pool: usize, stride: usize) -> Vec<*mut u8> {
    let mut out = Vec::new();
    if stride == 0 {
        return out;
    }
    let pool = cdecl0_ret::<*mut u8>(get_pool);
    if !plausible_ptr(pool as usize) || !memory_readable(pool as *const c_void, 0x0C) {
        return out;
    }
    let objects = (pool as *const *mut u8).read_unaligned();
    let flags = (pool.add(4) as *const *const u8).read_unaligned();
    let capacity = (pool.add(8) as *const u32).read_unaligned();
    let cap = (capacity as usize).min(4096);
    if cap == 0
        || !plausible_ptr(objects as usize)
        || !plausible_ptr(flags as usize)
        || !memory_readable(flags as *const c_void, cap)
    {
        return out;
    }
    for i in 0..cap {
        // `CPool::IsFreeSlotAtIndex`: bit 7 del flag = slot libre.
        if flags.add(i).read_unaligned() & 0x80 != 0 {
            continue;
        }
        let entity = objects.add(i * stride);
        if valid_entity_ptr(entity) {
            out.push(entity);
        }
    }
    out
}

unsafe fn read_entity(ptr: *mut u8, kind: EntityKind) -> EntityPhysics {
    let placement_pos = (ptr.add(0x04) as *const [f32; 3]).read_unaligned();
    let matrix = (ptr.add(0x14) as *const *mut u8).read_unaligned();
    let (pos, right, up, forward) = if !valid_matrix_ptr(matrix) {
        (placement_pos, [0.0; 3], [0.0; 3], [0.0; 3])
    } else {
        (
            (matrix.add(0x30) as *const [f32; 3]).read_unaligned(),
            (matrix as *const [f32; 3]).read_unaligned(),
            (matrix.add(0x10) as *const [f32; 3]).read_unaligned(),
            (matrix.add(0x20) as *const [f32; 3]).read_unaligned(),
        )
    };
    let health = match kind {
        EntityKind::Vehicle => (ptr.add(OFF_HEALTH_VEHICLE) as *const f32).read_unaligned(),
        EntityKind::Ped => (ptr.add(OFF_HEALTH_PED) as *const f32).read_unaligned(),
        // CObject no expone una vida comparable en el offsets que usamos.
        EntityKind::Object => 0.0,
    };
    EntityPhysics {
        ptr: ptr as usize,
        kind,
        model: (ptr.add(0x22) as *const u16).read_unaligned() as i32,
        pos,
        placement_pos,
        heading: (ptr.add(0x10) as *const f32).read_unaligned(),
        right,
        up,
        forward,
        velocity: (ptr.add(0x44) as *const [f32; 3]).read_unaligned(),
        turn_speed: (ptr.add(0x50) as *const [f32; 3]).read_unaligned(),
        friction_move: (ptr.add(0x5C) as *const [f32; 3]).read_unaligned(),
        friction_turn: (ptr.add(0x68) as *const [f32; 3]).read_unaligned(),
        force: (ptr.add(0x74) as *const [f32; 3]).read_unaligned(),
        torque: (ptr.add(0x80) as *const [f32; 3]).read_unaligned(),
        health,
    }
}

/// Captura vehículos y peds actualmente asignados en los pools del juego.
pub fn capture_world_physics() -> Vec<EntityPhysics> {
    let mut out = Vec::new();
    unsafe {
        for ptr in pool_slots(ADDR_GET_VEHICLE_POOL, VEHICLE_POOL_STRIDE) {
            if entity_matrix(ptr).is_some() {
                out.push(read_entity(ptr, EntityKind::Vehicle));
            }
        }
        for ptr in pool_slots(ADDR_GET_PED_POOL, PED_POOL_STRIDE) {
            if entity_matrix(ptr).is_some() {
                out.push(read_entity(ptr, EntityKind::Ped));
            }
        }
        // Los proyectiles son CObject del object pool; capturarlos aquí hace
        // que una bala en vuelo también retroceda si sigue viva en el slot.
        for ptr in pool_slots(ADDR_GET_OBJECT_POOL, OBJECT_POOL_STRIDE) {
            if entity_matrix(ptr).is_some() {
                out.push(read_entity(ptr, EntityKind::Object));
            }
        }
    }
    out
}

/// Captura sólo las explosions con contador activo.
pub fn capture_explosions() -> Vec<ExplosionSnapshot> {
    let mut out = Vec::new();
    unsafe {
        for i in 0..EXPLOSION_COUNT {
            let p = (ADDR_EXPLOSIONS + i * EXPLOSION_STRIDE) as *mut u8;
            let active = (p as *const u8).add(0x28).read_unaligned();
            if active == 0 {
                continue;
            }
            out.push(ExplosionSnapshot {
                index: i,
                kind: (p as *const i32).read_unaligned(),
                pos: (p.add(0x04) as *const [f32; 3]).read_unaligned(),
                radius: (p as *const f32).add(4).read_unaligned(),
                propagation: (p as *const f32).add(5).read_unaligned(),
                expire_time: (p as *const f32).add(8).read_unaligned(),
                damage: (p as *const f32).add(9).read_unaligned(),
                active_counter: active,
                make_sound: (p as *const u8).add(0x29).read_unaligned() != 0,
                created_time: (p as *const f32).add(11).read_unaligned(),
                particles_expire: (p as *const u32).add(12).read_unaligned(),
                visible_distance: (p as *const f32).add(13).read_unaligned(),
                ground_z: (p as *const f32).add(14).read_unaligned(),
                fuel_timer: (p as *const i32).add(15).read_unaligned(),
                fuel_dirs: [
                    (p.add(0x40) as *const [f32; 3]).read_unaligned(),
                    (p.add(0x4C) as *const [f32; 3]).read_unaligned(),
                    (p.add(0x58) as *const [f32; 3]).read_unaligned(),
                ],
                fuel_offsets: (p.add(0x64) as *const [f32; 3]).read_unaligned(),
                fuel_speeds: (p.add(0x70) as *const [f32; 3]).read_unaligned(),
            });
        }
    }
    out
}

pub fn restore_explosion(e: &ExplosionSnapshot) {
    if e.index >= EXPLOSION_COUNT {
        return;
    }
    let p = (ADDR_EXPLOSIONS + e.index * EXPLOSION_STRIDE) as *mut u8;
    unsafe {
        (p as *mut i32).write_unaligned(e.kind);
        // Los punteros creator/victim pueden apuntar a una entidad borrada
        // desde el snapshot. Reactivar el contador con esos punteros haría que
        // `CExplosion::Update()` los desreferenciara; los dejamos a null.
        (p.add(0x18) as *mut usize).write_unaligned(0);
        (p.add(0x1C) as *mut usize).write_unaligned(0);
        (p.add(0x04) as *mut [f32; 3]).write_unaligned(e.pos);
        (p as *mut f32).add(4).write_unaligned(e.radius);
        (p as *mut f32).add(5).write_unaligned(e.propagation);
        (p as *mut f32).add(8).write_unaligned(e.expire_time);
        (p as *mut f32).add(9).write_unaligned(e.damage);
        (p as *mut u8).add(0x28).write_unaligned(e.active_counter);
        (p as *mut u8).add(0x29).write_unaligned(e.make_sound as u8);
        (p as *mut f32).add(11).write_unaligned(e.created_time);
        (p as *mut u32).add(12).write_unaligned(e.particles_expire);
        (p as *mut f32).add(13).write_unaligned(e.visible_distance);
        (p as *mut f32).add(14).write_unaligned(e.ground_z);
        (p as *mut i32).add(15).write_unaligned(e.fuel_timer);
        (p.add(0x40) as *mut [f32; 3]).write_unaligned(e.fuel_dirs[0]);
        (p.add(0x4C) as *mut [f32; 3]).write_unaligned(e.fuel_dirs[1]);
        (p.add(0x58) as *mut [f32; 3]).write_unaligned(e.fuel_dirs[2]);
        (p.add(0x64) as *mut [f32; 3]).write_unaligned(e.fuel_offsets);
        (p.add(0x70) as *mut [f32; 3]).write_unaligned(e.fuel_speeds);
    }
}

/// Captura los `CProjectileInfo` activos y su objeto `CProjectile*`.
pub fn capture_projectiles() -> Vec<ProjectileSnapshot> {
    let mut out = Vec::new();
    unsafe {
        for i in 0..PROJECTILE_INFO_COUNT {
            let p = (ADDR_PROJECTILE_INFOS + i * PROJECTILE_INFO_STRIDE) as *mut u8;
            if (p as *const u8).add(0x10).read_unaligned() == 0 {
                continue;
            }
            out.push(ProjectileSnapshot {
                index: i,
                weapon: (p as *const u32).read_unaligned(),
                destroy_time: (p as *const i32).add(3).read_unaligned(),
                active: true,
                last_pos: (p.add(0x14) as *const [f32; 3]).read_unaligned(),
                object_ptr: (ADDR_PROJECTILE_OBJECTS as *const usize).add(i).read_unaligned(),
            });
        }
    }
    out
}

/// Restaura timers y última posición. Los punteros a creator/victim/FX se
/// dejan intactos: pueden referirse a entidades ya liberadas y tocarlos sería
/// peligroso. La física del objeto se restaura por el pool de objetos.
pub fn restore_projectile(p: &ProjectileSnapshot) {
    if p.index >= PROJECTILE_INFO_COUNT {
        return;
    }
    let base = (ADDR_PROJECTILE_INFOS + p.index * PROJECTILE_INFO_STRIDE) as *mut u8;
    unsafe {
        (base as *mut u32).write_unaligned(p.weapon);
        (base as *mut i32).add(3).write_unaligned(p.destroy_time);
        (base as *mut u8).add(0x10).write_unaligned(p.active as u8);
        (base.add(0x14) as *mut [f32; 3]).write_unaligned(p.last_pos);
    }
}

/// Punteros y modelos vivos ahora mismo, para no restaurar sobre un slot que
/// fue liberado y reutilizado por otra entidad mientras se grababa el buffer.
pub fn live_entity_models() -> std::collections::HashMap<usize, i32> {
    let mut map = std::collections::HashMap::new();
    unsafe {
        for (addr, stride) in [
            (ADDR_GET_VEHICLE_POOL, VEHICLE_POOL_STRIDE),
            (ADDR_GET_PED_POOL, PED_POOL_STRIDE),
            (ADDR_GET_OBJECT_POOL, OBJECT_POOL_STRIDE),
        ] {
            for ptr in pool_slots(addr, stride) {
                let model = (ptr.add(0x22) as *const u16).read_unaligned() as i32;
                map.insert(ptr as usize, model);
            }
        }
    }
    map
}

/// Restaura posición, orientación, velocidad lineal/angular y salud de una
/// entidad. La base de la matrix se escribe antes de `SetPosn` para no tocar
/// los campos internos de `RwMatrix` (flags/type).
pub fn restore_entity_physics(e: &EntityPhysics) {
    if e.ptr == 0 {
        return;
    }
    let ptr = e.ptr as *mut u8;
    let needed = match e.kind {
        EntityKind::Vehicle => OFF_HEALTH_VEHICLE + 4,
        EntityKind::Ped => OFF_HEALTH_PED + 4,
        EntityKind::Object => 0x90,
    };
    if !valid_entity_ptr(ptr) || !memory_readable(ptr as *const c_void, needed) {
        return;
    }
    unsafe {
        if let Some(matrix) = entity_matrix(ptr) {
            (matrix as *mut [f32; 3]).write_unaligned(e.right);
            (matrix.add(0x10) as *mut [f32; 3]).write_unaligned(e.up);
            (matrix.add(0x20) as *mut [f32; 3]).write_unaligned(e.forward);
        }
        (ptr.add(0x04) as *mut [f32; 3]).write_unaligned(e.placement_pos);
        (ptr.add(0x10) as *mut f32).write_unaligned(e.heading);
    }
    let void_ptr = ptr as *mut c_void;
    set_entity_position(void_ptr, e.pos);
    set_entity_velocity(void_ptr, e.velocity);
    unsafe {
        (ptr.add(0x50) as *mut [f32; 3]).write_unaligned(e.turn_speed);
        (ptr.add(0x5C) as *mut [f32; 3]).write_unaligned(e.friction_move);
        (ptr.add(0x68) as *mut [f32; 3]).write_unaligned(e.friction_turn);
        (ptr.add(0x74) as *mut [f32; 3]).write_unaligned(e.force);
        (ptr.add(0x80) as *mut [f32; 3]).write_unaligned(e.torque);
        match e.kind {
            EntityKind::Vehicle => {
                (ptr.add(OFF_HEALTH_VEHICLE) as *mut f32).write_unaligned(e.health)
            }
            EntityKind::Ped => {
                (ptr.add(OFF_HEALTH_PED) as *mut f32).write_unaligned(e.health)
            }
            EntityKind::Object => {}
        }
    }
}

// ---------------------------------------------------------------------------
// API segura
// ---------------------------------------------------------------------------

pub fn find_player_ped() -> Option<*mut c_void> {
    let p = unsafe { cdecl1_ret::<*mut c_void>(ADDR_FIND_PLAYER_PED, (-1i32) as u32) };
    if p.is_null() {
        None
    } else {
        Some(p)
    }
}

/// Posición efectiva: si hay matrix vinculada se lee de ella (offset 0x30),
/// si no, de `m_placement.m_vPosn` (offset 0x04).
pub fn entity_position(ptr: *mut c_void) -> [f32; 3] {
    let entity = ptr as *mut u8;
    if !valid_entity_ptr(entity) {
        return [0.0; 3];
    }
    unsafe {
        match entity_matrix(entity) {
            Some(matrix) => (matrix.add(0x30) as *const [f32; 3]).read_unaligned(),
            None => (entity.add(0x04) as *const [f32; 3]).read_unaligned(),
        }
    }
}

/// `CPhysical::m_vecMoveSpeed` (offset 0x44).
pub fn entity_velocity(ptr: *mut c_void) -> [f32; 3] {
    let entity = ptr as *mut u8;
    if !valid_entity_ptr(entity) {
        return [0.0; 3];
    }
    unsafe { (entity.add(0x44) as *const [f32; 3]).read_unaligned() }
}

pub fn set_entity_velocity(ptr: *mut c_void, vel: [f32; 3]) {
    let entity = ptr as *mut u8;
    if !valid_entity_ptr(entity) {
        return;
    }
    unsafe {
        (entity.add(0x44) as *mut [f32; 3]).write_unaligned(vel);
    }
}

pub fn set_entity_position(ptr: *mut c_void, pos: [f32; 3]) {
    let entity = ptr as *mut u8;
    if !valid_entity_ptr(entity) {
        return;
    }
    unsafe {
        // `CPlaceable::SetPosn` del juego escribe en `m_matrix+0x30..0x38` sin
        // validar el puntero. Un snapshot puede capturar una entidad con matrix
        // válida y encontrarla luego con un valor basura (p. ej. 0x2631) porque
        // el juego liberó/reutilizó el CMatrixLink. Llamar a SetPosn en ese
        // estado provoca el access violation en 0x1566E3B. Si la matrix no es
        // segura, escribimos directamente el placement de la entidad.
        if entity_matrix(entity).is_some() {
            thiscall3(
                ADDR_PLACEABLE_SET_POSN,
                ptr,
                pos[0].to_bits(),
                pos[1].to_bits(),
                pos[2].to_bits(),
            );
        } else {
            (entity.add(0x04) as *mut [f32; 3]).write_unaligned(pos);
        }
    }
}

pub fn player_health() -> f32 {
    match find_player_ped() {
        Some(p) => unsafe { *(p.add(0x540) as *const f32) },
        None => 0.0,
    }
}

pub fn set_player_health(health: f32) {
    if let Some(p) = find_player_ped() {
        unsafe {
            *(p.add(0x540) as *mut f32) = health.clamp(0.0, 100.0);
        }
    }
}

pub fn teleport_player(pos: [f32; 3]) {
    if let Some(p) = find_player_ped() {
        set_entity_position(p, pos);
        set_entity_velocity(p, [0.0; 3]);
    }
}

pub fn request_model(model: i32) {
    unsafe {
        cdecl2(
            ADDR_STREAMING_REQUEST_MODEL,
            model as u32,
            STREAMING_MISSION_FLAGS as u32,
        );
    }
}

pub fn has_model_loaded(model: i32) -> bool {
    if model < 0 {
        return false;
    }
    unsafe {
        let array = *(ADDR_STREAMING_INFO_PTR_REF as *const *mut u8);
        let needed = model as usize * 0x14 + 0x14;
        if !plausible_ptr(array as usize) || !memory_readable(array as *const c_void, needed) {
            return false;
        }
        // sizeof(CStreamingInfo) == 0x14; m_nLoadState == 0x10;
        // LOADSTATE_LOADED == 1.
        *array.add(model as usize * 0x14 + 0x10) == 1
    }
}

pub fn load_requested_models() {
    unsafe {
        cdecl1(ADDR_STREAMING_LOAD_ALL, 0);
    }
}

pub fn mark_model_deletable(model: i32) {
    if model <= 0 {
        return;
    }
    unsafe {
        cdecl1(ADDR_STREAMING_SET_DELETABLE, model as u32);
    }
}

/// `CEntity::SetModelIndex` es virtual (slot 5 de la vtable).
pub fn set_model_index(ptr: *mut c_void, model: i32) {
    if ptr.is_null() || model <= 0 {
        return;
    }
    unsafe {
        let vtable = *(ptr as *const *const usize);
        if !plausible_ptr(vtable as usize) || !memory_readable(vtable as *const c_void, 0x18) {
            return;
        }
        let method = *vtable.add(5);
        if plausible_ptr(method) && memory_readable(method as *const c_void, 0x10) {
            thiscall1(method, ptr, model as u32);
        }
    }
}

pub fn world_add(ptr: *mut c_void) {
    if !ptr.is_null() {
        unsafe {
            cdecl1(ADDR_WORLD_ADD, ptr as u32);
        }
    }
}

pub fn world_remove(ptr: *mut c_void) {
    if !ptr.is_null() {
        unsafe {
            cdecl1(ADDR_WORLD_REMOVE, ptr as u32);
        }
    }
}

/// Pide el modelo (idempotente) y lo crea sólo cuando el streaming ya lo tiene
/// cargado. Si aún no está listo devuelve `None`; el demo reintenta cada frame.
/// No se fuerza `LoadAllRequestedModels` para no bloquear el hilo principal.
pub fn spawn_vehicle(model: i32, pos: [f32; 3]) -> Option<EntityHandle> {
    request_model(model);
    if !has_model_loaded(model) {
        return None;
    }
    status_log(&format!(
        "spawn_vehicle: modelo {} cargado, creando en {:.1},{:.1},{:.1}",
        model, pos[0], pos[1], pos[2]
    ));
    let mem = unsafe {
        cdecl_model_vec3(
            ADDR_CARCTRL_CREATE_CAR_FOR_SCRIPT,
            model as u32,
            pos,
            0,
        )
    };
    status_log(&format!("spawn_vehicle: resultado {:?}", mem));
    if mem.is_null() {
        return None;
    }
    Some(EntityHandle {
        ptr: mem as usize,
        kind: EntityKind::Vehicle,
        model,
    })
}

pub fn spawn_ped(model: i32, pos: [f32; 3]) -> Option<EntityHandle> {
    request_model(model);
    if !has_model_loaded(model) {
        return None;
    }
    status_log(&format!(
        "spawn_ped: modelo {} cargado, creando en {:.1},{:.1},{:.1}",
        model, pos[0], pos[1], pos[2]
    ));
    let mem = unsafe {
        cdecl4_ret::<*mut c_void>(
            ADDR_CPOPULATION_ADD_PED,
            PED_TYPE_CIVMALE,
            model as u32,
            pos.as_ptr() as u32,
            0,
        )
    };
    status_log(&format!("spawn_ped: resultado {:?}", mem));
    if mem.is_null() {
        return None;
    }
    Some(EntityHandle {
        ptr: mem as usize,
        kind: EntityKind::Ped,
        model,
    })
}

pub fn delete_entity(handle: EntityHandle) {
    if handle.is_null() {
        return;
    }
    status_log(&format!(
        "delete_entity: {:?} model={} ptr={:#x}",
        handle.kind, handle.model, handle.ptr
    ));
    match handle.kind {
        // `CPopulation::RemovePed` hace `CWorld::Remove(ped); delete ped;`.
        EntityKind::Ped => unsafe {
            cdecl1(ADDR_CPOPULATION_REMOVE_PED, handle.ptr as u32);
        },
        // Para vehículos: sacarlos del mundo y llamar al destructor virtual
        // (slot 0 de la vtable = scalar deleting destructor, flags=1 → libera
        // el slot del pool). Igual que `CWorld::Remove(veh); delete veh;`.
        EntityKind::Vehicle | EntityKind::Object => {
            let ptr = handle.ptr as *mut c_void;
            world_remove(ptr);
            unsafe {
                let vtable = *(ptr as *const *const usize);
                let deleting_dtor = *vtable;
                if deleting_dtor != 0 {
                    thiscall1(deleting_dtor, ptr, 1);
                }
            }
        }
    }
    mark_model_deletable(handle.model);
}

/// Fija el reloj del juego a las 14:00:00 .. 14:30:00.
pub fn set_game_clock(hours: u8, minutes: u8, seconds: u16) {
    unsafe {
        *(ADDR_CLOCK_SECONDS as *mut u16) = seconds;
        *(ADDR_CLOCK_MINUTES as *mut u8) = minutes;
        *(ADDR_CLOCK_HOURS as *mut u8) = hours;
    }
}

/// Fuerza un tipo de clima (0 = soleado, 3 = lluvia, etc.).
pub fn set_weather(kind: i16) {
    unsafe {
        *(ADDR_WEATHER_FORCED as *mut i16) = kind;
        *(ADDR_WEATHER_NEW as *mut i16) = kind;
        *(ADDR_WEATHER_OLD as *mut i16) = kind;
    }
}

/// Tipo de clima actualmente activo, para guardarlo en cada snapshot.
pub fn current_weather() -> i16 {
    unsafe { *(ADDR_WEATHER_NEW as *const i16) }
}

/// Tiñe toda la pantalla durante el rebobinado. `alpha = 0` la quita.
/// Se escribe después de `CGame::Process`, por lo que `CDraw::DoFade()` lo
/// dibuja en el render de este mismo frame sin necesidad de `CCamera::Fade`.
pub fn set_screen_tint(r: u8, g: u8, b: u8, alpha: u8) {
    unsafe {
        *(ADDR_FADE_RED as *mut u8) = r;
        *(ADDR_FADE_GREEN as *mut u8) = g;
        *(ADDR_FADE_BLUE as *mut u8) = b;
        *(ADDR_FADE_VALUE as *mut u8) = alpha;
    }
}

pub fn clear_screen_tint() {
    set_screen_tint(0, 0, 0, 0);
}

pub fn set_text_scale(w: f32, h: f32) {
    unsafe {
        let f: unsafe extern "C" fn(f32, f32) = std::mem::transmute(ADDR_FONT_SET_SCALE);
        f(w, h);
    }
}

/// `CRGBA` tiene 4 bytes; se pasa por valor como un DWORD.
pub fn set_text_color(r: u8, g: u8, b: u8, a: u8) {
    let packed = (r as u32) | ((g as u32) << 8) | ((b as u32) << 16) | ((a as u32) << 24);
    unsafe {
        let f: unsafe extern "C" fn(u32) = std::mem::transmute(ADDR_FONT_SET_COLOR);
        f(packed);
    }
}

/// `CFont::PrintString` usa coordenadas en **píxeles** (no 0.0..1.0) y la
/// tabla de glifos del juego no es UTF-8: cualquier byte >= 0x80 se sustituye
/// por `?` para no dibujar símbolos corruptos.
pub fn draw_text(x: f32, y: f32, text: &str) {
    if text.is_empty() {
        return;
    }
    let mut bytes = Vec::with_capacity(text.len() + 1);
    for &b in text.as_bytes() {
        bytes.push(if b < 0x80 { b } else { b'?' });
    }
    bytes.push(0);
    unsafe {
        let f: unsafe extern "C" fn(f32, f32, *const c_char) =
            std::mem::transmute(ADDR_FONT_PRINT_STRING);
        f(x, y, bytes.as_ptr() as *const c_char);
    }
}

/// `flag = 0` → fundido a negro; `flag = 1` → fundido desde negro.
pub fn camera_fade(flag: bool, duration_sec: f32) {
    unsafe {
        thiscall2(
            ADDR_CAMERA_FADE,
            ADDR_THE_CAMERA as *mut c_void,
            duration_sec.to_bits(),
            if flag { 1 } else { 0 },
        );
    }
}

/// Imprime un mensaje en la consola del juego (útil para depuración).
pub fn debug_print(text: &str) {
    let mut bytes = Vec::with_capacity(text.len() + 1);
    bytes.extend_from_slice(text.as_bytes());
    bytes.push(0);
    unsafe {
        OutputDebugStringA(bytes.as_ptr() as *const c_char);
    }
}
