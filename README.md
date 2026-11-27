# GTA SA: 30-minute Timeloop + Rewind Tactical (Rust `.asi`)

Plugin para **GTA: San Andreas PC v1.0 US (32 bits)**. Compilado como `cdylib`
para `i686-pc-windows-msvc` y cargado por **Ultimate ASI Loader**.

## Diseño

- Un único hook de MinHook sobre `CGame::Process` (`0x53BEE0`). Toda la lógica
  del motor se ejecuta **en el hilo principal del juego**, sin hilos de lógica
  ni carreras de datos. `DllMain` sólo lanza un hilo de arranque que espera a
  que el módulo del juego esté listo y coloca el hook.
- `sa_sdk.rs` concentra **todas** las direcciones y los `unsafe` de membranes.
- El reloj, el buffer de rebobinado, el planificador y el conocimiento son
  estructuras Rust puras; la persistencia es `serde_json`.
- HUD: se usa **`CFont` nativo** en lugar de un hook de `EndScene`/imgui.
  Razón: `CFont::InitPerFrame` ya es llamado por `CGame::Process`; reutilizar
  el pipeline de fuentes del juego evita pelearse con RenderWare/D3D9, no
  rompe los overlays de otros plugins y no necesita restaurar estados de
  dispositivo. Es la opción más estable para un `cdylib` pequeño.

## Controles de prueba

| Tecla | Acción |
| --- | --- |
| `R` (pulsar) | Rebobina automáticamente hasta 15 s a velocidad 5x; mantenerla continúa el rebobinado |
| `F9` | Alterna overlay; al mantenerlo pulsado cicla `time_scale` x1/x10/x30 |
| `F10` | Fuerza reinicio del ciclo y volcado de eventos/pistas en consola y HUD |

## Compilación e instalación

```powershell
rustup target add i686-pc-windows-msvc
cd C:\Users\Ericson\timeloop_rewind_asi
cargo build --release
Copy-Item target\i686-pc-windows-msvc\release\timeloop_rewind_asi.dll `
          "C:\Program Files (x86)\Rockstar Games\GTA San Andreas\timeloop_rewind_asi.asi"
```

El archivo `timeloop_save.json` se crea junto a `gta-sa.exe` (o en el directorio
de trabajo del proceso) con las pistas descubiertas.

> Requiere Ultimate ASI Loader y GTA SA **1.0 US sin Steam DRM parcheado**;
> las direcciones son exclusivas de esa versión.

## Estado actual

- El HUD usa coordenadas nativas en píxeles y no llama a `CFont::InitPerFrame`
  desde el render del plugin.
- Los eventos intentan cargar los modelos de forma incremental y crean entidades
  únicamente cuando el streaming confirma que están disponibles.
- La limpieza elimina entidades mediante `CWorld::Remove` y los destructores o
  funciones de población correspondientes.
- Todo el progreso técnico, diagnóstico y próximos pasos se documenta en
  [PROGRESS.md](PROGRESS.md).
- El rebobinado restaura al jugador y las entidades del demo (vehículo y NPC);
  aún no rebobina de forma general todos los vehículos, peatones, balas o
  explosiones del juego.
