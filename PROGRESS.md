# Progreso de estabilización

## Estado actual (`v10-hold-rewind`)

El plugin compila para `i686-pc-windows-msvc`, pasa los tests del buffer de
rebobinado y el DLL resultante está copiado en:

```text
D:\Grand Theft Auto San Andreas\timeloop_rewind_asi.asi
```

La etiqueta del build se escribe al arrancar en `timeloop_status.log`:

```text
Engine iniciado [v10-hold-rewind] | pistas guardadas: N
Primer tick del motor OK | reloj 00:00 / 30:00
```

`v4` resolvió el crash de `CGame::Process` a los 5/10 s y el del buffer de
fuentes; `v5` corrigió el crash del NPC a los 20 s (confirmado en partida:
`clue_puerto_codigo` se desbloqueó a los `20.009691 s`). `v6` hace visible el
rebobinado y `v7` amplía el rebobinado a objetos, explosiones y proyectiles.
La verificación **dentro del juego** de `v6`/`v7` sigue pendiente.

## Cambios de los builds v6 y v7: que `R` parezca un rebobinado

El jugador reportó que `R` lo mandaba a Grove Street y que el clima cambiaba.
Tres causas distintas, todas corregidas:

1. **Apariencia de carga de partida.** A `REWIND_SPEED = 5.0` los 15 s de
   historia se reproducían en 3 s reales: un salto demasiado rápido para ver
   el tráfico retroceder. Bajado a `3.0` (≈5 s reales).
2. **Sin feedback visual.** Ahora `sa_sdk::set_screen_tint` escribe cian
   pulsante en `CDraw::FadeRed/Green/Blue/Value` (`0xC3EFA8..0xC3EFAB`) justo
   después del `CGame::Process` original, así que `CDraw::DoFade()` lo dibuja en
   el render de ese mismo frame. No se usa `CCamera::Fade` porque llega a alpha
   255 y taparía la escena. `tint_active` evita borrar un fundido del juego.
3. **Clima.** `Snapshot` guarda `CWeather::New` y el rewind lo restaura con
   `set_weather`, para que el clima no siga avanzando mientras el reloj va
   hacia atrás.

Grove Street en sí **no es un bug del rewind**: `spawn_pos` se captura al
arrancar y vale `[2490.0, -1662.0, 13.3]`. Si el jugador estuvo en Grove en los
últimos 15 s, el snapshot más antiguo devuelve ahí. El log ahora incluye
`pos antes -> pos del snapshot` en `REWIND INICIO` y `pos final` en `REWIND FIN`
para distinguirlo de un teleport. El teleport al spawn ocurre sólo al vencer el
reloj, morir o pulsar `F10`.

Además, el snapshot global incorpora:

- `CObjectPool` (`GetObjectPool` `0x404570`, stride `0x17C`), donde viven los
  `CProjectile` en vuelo. Se restauran en su slot; no se recrean si ya murieron.
- `CExplosion::aExplosions` (`0xC88950`, 16 × `0x7C`): tipo, posición, radio,
  propagación, expiración, creación, contador activo, sonido, partículas,
  distancia visible, `groundZ`, fuel y timers. `creator/victim` se ponen a null
  al restaurar para no desreferenciar entidades borradas.
- `gaProjectileInfo` (`0xC891A8`, 32 × `0x24`) y `ms_apProjectile` (`0xC89110`):
  arma, tiempo de destrucción, flag activo y última posición. Sólo se restauran
  si su `CProjectile*` sigue vivo en el pool.

Todas esas direcciones y strides se verificaron contra `gta-reversed`.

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

Se rebobinan jugador, clima, vehículos, peds, objetos/proyectiles en vuelo y
explosiones activas. **No** se rebobinan el daño de puertas/ruedas, las tareas
internas de IA, los peds borrados (para no alterar la población aleatoria), los
objetos ya destruidos ni el estado de los streams. Los efectos efímeros que ya
desaparecieron no se recrean: sólo vuelven al pasado si su slot sigue vivo.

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

El NPC y `clue_puerto_codigo` ya están confirmados en partida. La prueba
pendiente de `v7` es confirmar que `R` muestra el tinte cian, que el tráfico y
las explosiones retroceden a 3x y que no aparece un crash nuevo al restaurar
efectos. Si aparece uno, revisar primero `REWIND INICIO` (posiciones y conteo
de explosiones/balas) y después la cola de `CFont` antes de tocar los pools.

## Fix del access violation al capturar objetos (`v8-safe-pool-capture`)

El crash `0xC0000005` en `timeloop_rewind_asi.asi +0x7770` no estaba en
`CGame::Process` ni en la restauración: el desensamblado del RVA `0x7770`
mostraba `mov edx,[ecx+38h]` dentro de la captura de la matrix (`@0x30/@0x38`),
con `ECX = 0xFFFFFFFF`, es decir, `CPlaceable::m_matrix` (entity+`0x14`)
contenía un valor inválido en un slot marcado como ocupado del object pool.

`CObjectPool` y el stride `0x17C` son correctos (confirmado en `gta-reversed`:
`VALIDATE_SIZE(CObject, 0x17C)` y `CPool` con objetos en `+0`, flags de 1 byte
en `+4` y capacidad en `+8`). El fallo era asumir que todo slot ocupado tenía
una matrix válida.

`v8` añade validación defensiva en `sa_sdk.rs` antes de cualquier lectura:

- `VirtualQuery` comprueba que el rango de memoria está confirmado y legible.
- `plausible_ptr` descarta direcciones bajas, no alineadas y los patrones
  típicos de memoria libre (`0xFFFFFFFF`, `0xCDCDCDCD`, `0xDEDEDEDE`, `0xFEEEFEEE`).
- `pool_slots` valida el pool, los arrays de objetos/flags, la capacidad y cada
  entidad (incluida su vtable) antes de devolver el slot.
- `entity_matrix` devuelve `None` para matrices inválidas; la captura usa la
  posición de placement (o salta la entidad) en vez de leer `+0x30/+0x38`.
- `restore_entity_physics`, `entity_position`, `set_entity_position` y
  `set_model_index` aplican las mismas comprobaciones antes de escribir o
  llamar por vtable.

La prueba en partida debe repetir `R` tras 15 s y comprobar en
`timeloop_status.log` que aparece `Engine iniciado [v8-safe-pool-capture]`,
`REWIND INICIO` y `REWIND FIN` sin el access violation.

## Fix del access violation al pulsar `R` (`v9-safe-setposn`)

El jugador reportó:

```text
Unhandled exception at 0x01566E3B in gta_sa.exe (+0x1166e3b)
0xC0000005: Access violation writing location 0x00002661
EAX=0x00002631  ECX=0x1766CE00  EBX=0x00420B80
```

`0x420B80` (`CPlaceable::SetPosn`) contiene un `jmp 01566E30` colocado por otro
plugin/hook del juego. El desensamblado de esa dirección muestra:

```asm
01566E30: mov  eax,[ecx+14h]       ; m_matrix
01566E33: test eax,eax
01566E35: mov  edx,[esp+4]
01566E39: je   01566E55
01566E3B: mov  [eax+30h],edx       ; EAX = 0x2631 -> 0xC0000005
```

Causa: `restore_entity_physics` ya evitaba escribir la matrix cuando no era
segura, pero después llamaba sin condición a `set_entity_position`, que delega
en `CPlaceable::SetPosn`. El juego liberó/reutilizó el `CMatrixLink` entre la
captura y el rewind, dejando `m_matrix = 0x2631` en una entidad por lo demás
válida; la función del juego sólo comprueba `NULL` y escribe en `+0x30`.

Corrección en `v9`: `set_entity_position` valida la matrix con `entity_matrix`
antes de llamar a `SetPosn`. Si la matrix no es segura, escribe directamente
`m_placement.m_vPosn` (`entity+0x04`) y no entra en la función del juego. El
resto de la restauración (velocidad, rotación de placement, salud) sigue igual.

Prueba pendiente: tras 15 s pulsar `R` y verificar `REWIND INICIO`/`REWIND FIN`
sin crash en `timeloop_status.log`.

## Cambio del build v10: rewind táctil y fix de `ResolveReferences` (`v10-hold-rewind`)

El usuario pidió que `R` no salte al pasado: “poco a poco, como una película”,
sólo mientras mantenga la tecla, y que al soltarla vuelva la normalidad.

Cambios funcionales:

- Se eliminaron `prev_r` y `rewind_auto_remaining`. Ya no hay ráfaga de
  `WINDOW / REWIND_SPEED` al detectar el flanco de `R`.
- `rewind_requested = key_r && !fade.pending`: el buffer se consume exactamente
  mientras `R` esté abajo. Al soltarla, `RewindEngine` deja de consumir y vuelve
  a grabar snapshots.
- `REWIND_SPEED` pasó de `3.0` a `1.0`: un snapshot de 50 ms por frame real.
  Mantener `R` dos segundos retrocede dos segundos; soltar antes evita llegar al
  snapshot más antiguo (por ejemplo, Grove Street).
- El test de velocidad ahora comprueba que el primer y el segundo frame consumen
  los ticks 19 y 18, no un avance acelerado.

Crash aparecido al probar `v9` (después del fix de `SetPosn`):

```text
Unhandled exception at 0x00571A50 in gta_sa.exe (+0x171a50)
0xC0000005: Access violation reading location 0x4948455A
EAX=0x49484556  ECX=0x1765CDE8
```

Backtrace: `CGame::Process` → `CPopulation::ManagePopulation` → `ManageObject`
→ `ConvertToDummyObject` → `CObject::~CObject` → `CEntity::ResolveReferences`.

`0x49484556` son los bytes ASCII `VEHI`, es decir `m_pReferences` de una
`CEntity` reutilizada contenía un tag de otro tipo. El desensamblado muestra:

```asm
00571A40: mov eax,[ecx+24h]   ; m_pReferences
00571A50: mov edx,[eax+4]     ;Access violation
```

Causa probable: `WorldPhysics::restore()` escribía la física guardada sobre
`CObject` del object pool. `CPopulation` libera y reasigna esos slots; al
restaurar sobre uno ya convertido en dummy se corrompía su reference list y el
juego crasheaba al borrarlo más tarde.

Correcciones en `v10`:

- `WorldPhysics::restore()` omite `EntityKind::Object` y cuenta esas entradas
  como `skipped`. Los objetos siguen capturándose para el log, pero no se
  restauran ni se recrean.
- `valid_entity_ptr` comprueba `m_pReferences` (`entity+0x24`) antes de aceptar
  una entidad como destino.
- `entity_matrix` exige `m_pOwner == entity` en `CMatrixLink+0x48`, además de
  memoria legible. Una matrix libre puede apuntar a memoria válida pero ya
  pertenecer a otra entidad.

Prueba pendiente en partida: reiniciar el juego, esperar a que se llene el
buffer, mantener `R` unos segundos y soltar. En `timeloop_status.log` debe
aparecer `Engine iniciado [v10-hold-rewind]`, `REWIND INICIO`, `REWIND FIN` y no
el access violation en `0x00571A50`.
