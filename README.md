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
| `R` (pulsar) | Activa una ráfaga de rebobinado de hasta `15 s` de juego a velocidad `3x` (≈5 s reales). La pantalla se tiñe de cian pulsante mientras se ve el mundo retroceder. Mantenerla continúa mientras quede buffer. |
| `F9` (toque) | Alterna el overlay del HUD. |
| `F9` (mantener) | Cicla `time_scale` x1 / x10 / x30. |
| `F10` | Fuerza el reinicio del ciclo con fade, limpieza y teleport al spawn. |

El HUD muestra `TIMELOOP C<n> MM:SS / 30:00 <ESTADO> x<escala> B<s>`;
`B` es la historia disponible, de `0.0` a `15.0` s. El estado `REWIND` significa
que el reloj y los eventos están congelados mientras se restaura la física.

## Rebobinado físico

Cada `50 ms` se guarda un snapshot (300 instantes = 15 s). Cada snapshot
incluye:

- Jugador: posición, velocidad, salud y clima activo.
- **Vehículos, peds y objetos asignados en los pools del juego**: posición
  efectiva y `m_placement`, heading, base completa de la matrix (rotación real),
  velocidad lineal, velocidad angular, velocidades de fricción, fuerzas, torque
  y salud (vehículos/peds). Los objetos incluyen los `CProjectile` en vuelo.
- **Explosiones activas** (`CExplosion[16]`) y **proyectiles** (`gaProjectileInfo[32]`):
  tipo, posición, radios, tiempos de expiración/creación, contador activo y
  última posición.
- Estado del scheduler y del demo: reloj, flags de entrega/contacto y handles
  del vehículo y NPC del evento.

Al pulsar `R` se consumen snapshots en orden inverso. Por cada instante se
restaura el mundo completo, se reescribe el reloj con `LoopManager::rewind_to`
y se recoloca el scheduler con `ScheduleEngine::seek`, de modo que un coche que
el demo estaba moviendo hacia la entrega retrocede con él.

Durante la ráfaga la pantalla se tiñe de cian pulsante (escrito directamente en
`CDraw::FadeRed/Green/Blue/Value`, después del `CGame::Process` original) y el
clima se reescribe con el del snapshot. Así el gesto se percibe como un
rebobinado y no como una carga de partida. `REWIND_SPEED = 3.0`: los 15 s de
historia tardan ~5 s reales en reproducirse, tiempo suficiente para ver el
tráfico moverse hacia atrás.

Detalles de alcance:

- Las entidades que siguen vivas se restauran en su mismo slot.
- Los vehículos que desaparecieron se vuelven a crear si su modelo está cargado
  y estaban a menos de `150 m` del jugador.
- Los peds que desaparecieron **no** se recrean, para no alterar la población
  aleatoria del juego.
- Los objetos del `CObjectPool` (incluidos los `CProjectile` en vuelo) se
  rebobinan en su slot original, pero no se recrean si ya fueron borrados.
- Las explosiones activas recuperan posición, radio, contador y timers. Sus
  punteros `creator/victim` se dejan a null al restaurar para no desreferenciar
  una entidad ya eliminada.
- Los handles del demo se reenlazan con la entidad restaurada; si ya no existe
  se busca por modelo y posición antes de spawnear una copia.
- **No se rebobinan** el daño de puertas/ruedas, los estados internos de
  IA/tasks ni los streams. Ésa es la frontera actual del sistema.

`timeloop_status.log` registra `REWIND INICIO` y `REWIND FIN` con el instante,
el número de entidades del snapshot, cuántas se restauraron/recrearon, cuántas
explosiones/balas se rebobinaron y la posición del jugador antes/después. Si al
pulsar `R` aparece Grove Street, comprueba ese par de posiciones: significa que
el snapshot más antiguo del buffer ya estaba en Grove Street, no que el plugin
haya ejecutado un teleport al spawn (`DEFAULT_SPAWN`). El teleport al spawn sólo
ocurre en el reinicio del ciclo (vencimiento, muerte o `F10`).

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

La etiqueta del build actual es `v9-safe-setposn` y aparece en
`timeloop_status.log` como `Engine iniciado [v9-safe-setposn] | ...`.

`timeloop_save.json` se crea en el directorio de trabajo del juego, junto a
`gta_sa.exe`. Las direcciones son exclusivas de GTA SA **1.0 US x86**; no
requiere Steam DRM parcheado.

## Estado

El build `v9-safe-setposn` compila, pasa los tests y está copiado en
`D:\Grand Theft Auto San Andreas\timeloop_rewind_asi.asi`. Incluye el fix del
`ePedType` de `v5`, el rebobinado visible de `v6` (tinte cian, clima y velocidad
3x), el rebobinado de objetos, explosiones y proyectiles de `v7`, la validación
defensiva del pool de `v8` y el fix de `v9` que impide llamar a
`CPlaceable::SetPosn` cuando la matrix de la entidad quedó inválida durante el
rewind. El diagnóstico de los crashes está en [PROGRESS.md](PROGRESS.md).
