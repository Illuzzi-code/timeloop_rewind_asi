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

pub const ADDR_FONT_SET_SCALE: usize = 0x719380; // void CFont::SetScale(float, float)
pub const ADDR_FONT_SET_COLOR: usize = 0x719430; // void CFont::SetColor(CRGBA)
pub const ADDR_FONT_INIT_PER_FRAME: usize = 0x719800; // void CFont::InitPerFrame()
pub const ADDR_FONT_PRINT_STRING: usize = 0x71A700; // void CFont::PrintString(float, float, const char*)

pub const ADDR_CAMERA_FADE: usize = 0x50AC20; // void CCamera::Fade(float, short)
pub const ADDR_THE_CAMERA: usize = 0xB6F028; // CCamera TheCamera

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

// Tipos de entidad usados por el demo
pub const PED_TYPE_CIVILIAN: u32 = 3;
pub const VEHICLE_CREATED_BY_MISSION: u32 = 3;
pub const MODEL_INFERNUS: i32 = 401;
pub const MODEL_MALE01: i32 = 7;

// ---------------------------------------------------------------------------
// Shims para funciones miembro __thiscall de MSVC x86
// ---------------------------------------------------------------------------
// En x86, `this` va en ECX y el resto de argumentos en la pila (de derecha a
// izquierda). Rust no tiene ABI `thiscall`, así que se hace con asm explícito.
// Se usa EAX para la dirección, ECX para `this` y EDX/ESI/EDI para los args.

#[inline(never)]
unsafe fn thiscall0(addr: usize, this: *mut c_void) {
    // `this` ya está fijado en ECX por el operando explícito.
    asm!("call eax", in("ecx") this, in("eax") addr);
}

#[inline(never)]
unsafe fn thiscall1(addr: usize, this: *mut c_void, a: u32) {
    asm!(
        "push {a}",
        "call eax",
        "add esp, 4",
        a = in(reg) a,
        in("ecx") this,
        in("eax") addr,
    );
}

#[inline(never)]
unsafe fn thiscall2(addr: usize, this: *mut c_void, a: u32, b: u32) {
    asm!(
        "push {b}",
        "push {a}",
        "call eax",
        "add esp, 8",
        a = in(reg) a,
        b = in(reg) b,
        in("ecx") this,
        in("eax") addr,
    );
}

#[inline(never)]
unsafe fn thiscall3(addr: usize, this: *mut c_void, a: u32, b: u32, c: u32) {
    asm!(
        "push {c}",
        "push {b}",
        "push {a}",
        "call eax",
        "add esp, 12",
        a = in(reg) a,
        b = in(reg) b,
        c = in(reg) c,
        in("ecx") this,
        in("eax") addr,
    );
}

#[inline(always)]
unsafe fn cdecl0(addr: usize) {
    let f: unsafe extern "C" fn() = std::mem::transmute(addr);
    f();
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntityKind {
    Vehicle,
    Ped,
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
    if ptr.is_null() {
        return [0.0; 3];
    }
    unsafe {
        let matrix = *(ptr.add(0x14) as *const *mut c_void);
        if matrix.is_null() {
            *(ptr.add(0x04) as *const [f32; 3])
        } else {
            *(matrix.add(0x30) as *const [f32; 3])
        }
    }
}

/// `CPhysical::m_vecMoveSpeed` (offset 0x44).
pub fn entity_velocity(ptr: *mut c_void) -> [f32; 3] {
    if ptr.is_null() {
        return [0.0; 3];
    }
    unsafe { *(ptr.add(0x44) as *const [f32; 3]) }
}

pub fn set_entity_velocity(ptr: *mut c_void, vel: [f32; 3]) {
    if ptr.is_null() {
        return;
    }
    unsafe {
        *(ptr.add(0x44) as *mut [f32; 3]) = vel;
    }
}

pub fn set_entity_position(ptr: *mut c_void, pos: [f32; 3]) {
    if ptr.is_null() {
        return;
    }
    unsafe {
        thiscall3(
            ADDR_PLACEABLE_SET_POSN,
            ptr,
            pos[0].to_bits(),
            pos[1].to_bits(),
            pos[2].to_bits(),
        );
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
        if array.is_null() {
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
        let method = *vtable.add(5);
        if method != 0 {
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

pub fn spawn_vehicle(model: i32, pos: [f32; 3]) -> Option<EntityHandle> {
    request_model(model);
    load_requested_models();
    if !has_model_loaded(model) {
        return None;
    }
    let mem = unsafe { cdecl1_ret::<*mut c_void>(ADDR_VEHICLE_NEW, 0x1000) };
    if mem.is_null() {
        return None;
    }
    unsafe {
        thiscall3(
            ADDR_AUTOMOBILE_CTOR,
            mem,
            model as u32,
            VEHICLE_CREATED_BY_MISSION,
            1,
        );
    }
    set_model_index(mem, model);
    set_entity_position(mem, pos);
    set_entity_velocity(mem, [0.0; 3]);
    world_add(mem);
    Some(EntityHandle {
        ptr: mem as usize,
        kind: EntityKind::Vehicle,
        model,
    })
}

pub fn spawn_ped(model: i32, pos: [f32; 3]) -> Option<EntityHandle> {
    request_model(model);
    load_requested_models();
    if !has_model_loaded(model) {
        return None;
    }
    let mem = unsafe { cdecl1_ret::<*mut c_void>(ADDR_PED_NEW, 0x79C) };
    if mem.is_null() {
        return None;
    }
    unsafe {
        thiscall2(
            ADDR_CIVILIAN_PED_CTOR,
            mem,
            PED_TYPE_CIVILIAN,
            model as u32,
        );
    }
    set_model_index(mem, model);
    set_entity_position(mem, pos);
    world_add(mem);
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
    world_remove(handle.ptr as *mut c_void);
    unsafe {
        let dtor = match handle.kind {
            EntityKind::Ped => ADDR_PED_DELETE,
            EntityKind::Vehicle => ADDR_VEHICLE_DELETE,
        };
        cdecl1(dtor, handle.ptr as u32);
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

/// Congela el avance natural del reloj (el plugin lo escribe cada frame).
pub fn freeze_natural_clock(frozen: bool) {
    unsafe {
        *(ADDR_CLOCK_MS_PER_MINUTE as *mut u32) = if frozen { u32::MAX } else { 25_000 };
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

pub fn font_init_per_frame() {
    unsafe {
        cdecl0(ADDR_FONT_INIT_PER_FRAME);
    }
}

pub fn draw_text(x: f32, y: f32, text: &str) {
    if text.is_empty() {
        return;
    }
    let mut bytes = Vec::with_capacity(text.len() + 1);
    bytes.extend_from_slice(text.as_bytes());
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
