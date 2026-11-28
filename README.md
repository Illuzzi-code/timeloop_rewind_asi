# GTA SA: 30-minute Timeloop + Rewind Tactical (Rust `.asi`)

Plugin para **GTA: San Andreas PC v1.0 US (32 bits)**. Compilado como `cdylib`
para `i686-pc-windows-msvc` y cargado por un loader ASI (en la instalación de
pruebas, `vorbisFile.dll` = Silent ASI loader).

## Diseño

- Un único hook de MinHook sobre `CGame::Process` (`0x53BEE0`). Toda la lógica
  se ejecuta **en el hilo principal del juego**. `DllMain` sólo lanza el hilo de
  instalación; nunca hace trabajo bajo el loader lock.
- `sa_sdk.rs` concentra **todas** las direcciones y todo el `unsafe`: pools,
  offsets, structs mínimas, shims `__thiscall` y llamadas al juego.
- `physics_rewind.rs` captura y restaura la física del mundo usando sólo los
  wrappers seguros de `sa_sdk.rs`. El resto de módulos son Rust seguro.
- Reloj exacto `0.0..1800.0` s, mostrado en el juego como `14:00:00..14:30:00`.
- Persistencia de pistas con `serde_json` en `timeloop_save.json`.
- HUD con `CFont` nativo y una sola línea corta por frame para no desbordar el
  buffer de fuentes del juego.

## Controles

| Tecla | Acción |
| --- | --- |
| `R` (pulsar) | Activa una ráfaga de rebobinado de hasta `15 s` de juego a velocidad `5x` (≈3 s reales). Mantenerla continúa mientras quede buffer. |
| `F9` (toque) | Alterna el overlay del HUD. |
| `F9` (mantener) | Cicla `time_scale` x1 / x10 / x30. |
| `F10` | Fuerza el reinicio del ciclo con fade, limpieza y teleport al spawn. |

El HUD muestra `TIMELOOP C<n> MM:SS / 30:00 <ESTADO> x<escala> B<s>`;
`B` es la historia disponible, de `0.0` a `15.0` s. El estado `REWIND` significa
que el reloj y los eventos están congelados mientras se restaura la física.

## Rebobinado físico

Cada `50 ms` se guarda un snapshot (300 instantes = 15 s). Cada snapshot
incluye:

- Jugador: posición, velocidad y salud.
- **Todos los vehículos y peds asignados en los pools del juego**: posición
  efectiva y `m_placement`, heading, base completa de la matrix (rotación real),
  velocidad lineal, velocidad angular, velocidades de fricción, fuerzas, torque
  y salud.
- Estado del scheduler y del demo: reloj, flags de entrega/contacto y handles
  del vehículo y NPC del evento.

Al pulsar `R` se consumen snapshots en orden inverso. Por cada instante se
restaura el mundo completo, se reescribe el reloj con `LoopManager::rewind_to`
y se recoloca el scheduler con `ScheduleEngine::seek`, de modo que un coche que
el demo estaba moviendo hacia la entrega retrocede con él.

Detalles de alcance:

- Las entidades que siguen vivas se restauran en su mismo slot.
- Los vehículos que desaparecieron se vuelven a crear si su modelo está cargado
  y estaban a menos de `150 m` del jugador.
- Los peds que desaparecieron **no** se recrean, para no alterar la población
  aleatoria del juego.
- Los handles del demo se reenlazan con la entidad restaurada; si ya no existe
  se busca por modelo y posición antes de spawnear una copia.
- **No se rebobinan** proyectiles, explosiones, objetos del mundo, daño de
  puertas/ruedas ni estados internos de IA/tasks. Esa es la frontera actual del
  sistema.

`timeloop_status.log` registra `REWIND INICIO` y `REWIND FIN` con el instante,
el número de entidades del snapshot y cuántas se restauraron/recrearon.

## Compilación e instalación

```powershell
$env:PATH="$env:USERPROFILE\.cargo\bin;$env:PATH"
rustup target add i686-pc-windows-msvc
cd C:\Users\Ericson\timeloop_rewind_asi
cargo build --release
cargo test --release
Copy-Item target\i686-pc-windows-msvc\release\timeloop_rewind_asi.dll `
          "D:\Grand Theft Auto San Andreas\timeloop_rewind_asi.asi"
```

La etiqueta del build actual es `v5-pedtype-fix` y aparece en
`timeloop_status.log` como `Engine iniciado [v5-pedtype-fix] | ...`.

`timeloop_save.json` se crea en el directorio de trabajo del juego, junto a
`gta_sa.exe`. Las direcciones son exclusivas de GTA SA **1.0 US x86**; no
requiere Steam DRM parcheado.

## Estado

El build `v5-pedtype-fix` compila, pasa los tests y está copiado en
`D:\Grand Theft Auto San Andreas\timeloop_rewind_asi.asi`. Corrige el crash a
los 20 s en `CPopulation::AddPed+0x2d1` causado por pasar `PED_TYPE_PLAYER2 (1)`
en vez de `PED_TYPE_CIVMALE (4)`. La verificación dentro del juego de este
build concreto está pendiente; el diagnóstico detallado está en
[PROGRESS.md](PROGRESS.md).
