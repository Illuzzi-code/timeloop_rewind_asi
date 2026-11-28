# Progreso de estabilización

## Estado actual (`v5-pedtype-fix`)

El plugin compila para `i686-pc-windows-msvc`, pasa los tests del buffer de
rebobinado y el DLL resultante está copiado en:

```text
D:\Grand Theft Auto San Andreas\timeloop_rewind_asi.asi
```

La etiqueta del build se escribe al arrancar en `timeloop_status.log`:

```text
Engine iniciado [v5-pedtype-fix] | pistas guardadas: N
Primer tick del motor OK | reloj 00:00 / 30:00
```

La verificación **dentro del juego** de este build concreto sigue pendiente. El
build anterior (`v4`) ya había resuelto el crash de `CGame::Process` a los
5/10 s y el del buffer de fuentes; `v5` corrige el crash del NPC a los 20 s.

## Cambio del build v5: crash de `CPopulation::AddPed` a los 20 s

El jugador reportó:

```text
0x006129E1 in gta_sa.exe (+0x2129e1) = CPopulation::AddPed+0x2d1
0xC0000005: Access violation reading location 0x00000014
```

Causa raíz: `PED_TYPE_CIVMALE` estaba definido como `1` en `sa_sdk.rs`, pero en
`ePedType` de GTA SA 1.0 US los valores son:

```text
PLAYER1=0, PLAYER2=1, PLAYER_NETWORK=2, PLAYER_UNUSED=3,
CIVMALE=4, CIVFEMALE=5, COP=6 ...
```

Con `pedType = 1` (`PLAYER2`), `CPopulation::AddPed` no entra en ningún caso del
`switch` que construye el ped; el puntero queda nulo y justo después ejecuta
`ped->SetPosn(createAtPos)` (gta-reversed marca ese punto como `0x6129D9`). La
lectura de `m_pMatrix` en `+0x14` sobre `NULL` produce exactamente el acceso a
`0x00000014` en `0x6129E1`. El crash coincide con el evento del NPC, que arranca
a los 20 s, por lo que **no es un fallo de Project2DFX ni de `popcycle.dat`**:
las direcciones del backtrace que mencionan `TimedObjectsDrawDistance` son
ruido de otros plugins.

Corrección: `PED_TYPE_CIVMALE = 4` y comentario con la tabla de `ePedType` en
`src/sa_sdk.rs`. El modelo del contacto sigue siendo `MODEL_MALE01 = 7` y la
llamada mantiene `makeWander = false`, igual que el ejemplo de
`CPopulation::AddPed(PED_TYPE_CIVMALE, MODEL_MALE01, ...)` de gta-reversed.

## Cambios del build v4

- `physics_rewind.rs` captura el estado físico de **vehículos y peds de los
  pools del juego** cada 50 ms y lo guarda compartido (`Arc`) dentro de cada
  snapshot del buffer de 300 entradas (15 s).
- Se restauran posición efectiva y `m_placement`, heading, base de la matrix
  (rotación real), velocidad lineal, velocidad angular, velocidades de
  fricción, fuerzas, torque y salud.
- El slot original se reutiliza si sigue asignado con el mismo modelo. Un
  vehículo desaparecido se recrea sólo si su modelo está cargado y estaba a
  menos de 150 m del jugador; un ped desaparecido no se recrea.
- Los handles del demo se reenlazan con la entidad ya restaurada, buscando por
  modelo/posición antes de crear una copia. Así no aparecen coches duplicados.
- `LoopManager::rewind_to` y `ScheduleEngine::seek` devuelven reloj y eventos al
  instante del snapshot. Las flags de entrega/contacto también se restauran.
- Una pulsación de `R` activa una ráfaga de hasta 15 s de juego a velocidad 5x.
  Durante la ráfaga el reloj, el scheduler y la detección de muerte quedan
  congelados; al agotarse el buffer la ráfaga se corta y el ciclo continúa.
- `timeloop_status.log` registra `REWIND INICIO` y `REWIND FIN` con el instante,
  entidades del snapshot, entidades restauradas y recreadas.
- El HUD sigue en una sola línea —necesario para no repetir el crash del buffer
  de fuentes— pero ahora incluye `B<s>` con los segundos de historia disponible.

## Verificación estática realizada

- Pools: `GetVehiclePool` (`0x404560`) y `GetPedPool` (`0x404550`) leídos del
  propio `gta_sa.exe` 1.0 US; CPool con objetos en `+0`, flags en `+4`
  (bit 7 = slot libre) y capacidad en `+8`.
- Stride de slots verificado en el binario: `0xA18` para vehículos
  (`CVehicle::operator new`) y `0x7C4` para peds (`CPedPool::GetAtRef`).
- Offset de modelo `0x22` y salud de peds `0x540` confirmados con
  `gta-reversed`/MTA; salud de vehículos `0x4C0` (MTA lo anota como byte 1216).
- Velocidades físicas confirmadas en `CPhysical`: `m_vecMoveSpeed` `0x44`,
  `m_vecTurnSpeed` `0x50`, fricción/fuerza/torque `0x5C`, `0x68`, `0x74`, `0x80`.
- `cargo build --release` y `cargo test --release` terminan sin errores.

## Historial de crashes ya corregidos

- Crash a los 5/10 s en `CGame::Process`: resuelto; toda la lógica quedó dentro
  del detour del hilo principal y el engine usa `try_lock`.
- Crash en `CFont::RenderFontBuffer` / `RenderIndexedPrimitive`: mitigado con un
  HUD de una sola línea y sin llamadas adicionales a `CFont::InitPerFrame`.
- Crash en `CPopulation::AddPed`: primero se mitigó spawneando el NPC junto al
  jugador y esperando a que el modelo esté cargado; la causa definitiva era el
  `ePedType` erróneo y se corrigió en `v5` (`CIVMALE = 4`).
- El reloj natural no se congela mediante `CClock::ms_nMillisecondsPerGameMinute`;
  el motor lo reescribe cada frame con valores normales.

## Frontera actual del rebobinado

Se rebobinan jugador, vehículos y peds. **No** se rebobinan proyectiles,
explosiones, objetos del mundo, daño de puertas/ruedas, tareas de IA ni el
estado de los streams. Los peds borrados no vuelven a aparecer para no alterar
la población aleatoria. Esa es la limitación deliberada de esta versión.

## Comandos exactos

```powershell
$env:PATH="$env:USERPROFILE\.cargo\bin;$env:PATH"
cd C:\Users\Ericson\timeloop_rewind_asi
cargo build --release
cargo test --release
Copy-Item target\i686-pc-windows-msvc\release\timeloop_rewind_asi.dll `
  "D:\Grand Theft Auto San Andreas\timeloop_rewind_asi.asi"
```

Después de ejecutar el juego se revisan:

```text
D:\Grand Theft Auto San Andreas\timeloop_status.log
D:\Grand Theft Auto San Andreas\timeloop_save.json
```

La prueba pendiente es confirmar en partida que el NPC aparece al llegar a
20 s, que se desbloquea `clue_puerto_codigo`, que `R` retrocede también el
tráfico y que el HUD con `B<s>` no vuelve a provocar el crash del buffer de
fuentes. Si aparece un crash nuevo, el próximo paso es revisar la cola de
`CFont` antes de tocar los pools.
