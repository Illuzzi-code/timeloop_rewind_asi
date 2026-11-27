# Progreso de estabilizacion

## Estado

El proyecto ya compila para `i686-pc-windows-msvc` y el plugin se carga desde el
loader ASI. El arranque queda registrado en `timeloop_status.log`.

## Correcciones aplicadas

- Se eliminó `CFont::InitPerFrame` del HUD. El frame del juego ya inicializa el
  buffer de fuentes antes de ejecutar el detour.
- El HUD usa coordenadas de píxel de GTA SA y texto ASCII seguro para `CFont`.
- Los shims `__thiscall` conservan el convenio de limpieza del callee y no
  agregan una limpieza manual de pila despues de `call`.
- El demo solicita modelos de streaming y reintenta el spawn en `on_update`
  sin llamar a `LoadAllRequestedModels` desde cada frame.
- El vehiculo usa `CCarCtrl::CreateCarForScript` y el NPC usa
  `CPopulation::AddPed`.
- Los identificadores usan `MISSION=2` para vehiculos y `CIVMALE=1` para NPC.
- La entidad vehiculo se elimina con `CWorld::Remove` y su destructor virtual
  con el flag de borrado. Los peds usan `CPopulation::RemovePed`.
- Se quitaron llamadas redundantes a `SetModelIndex` y al congelamiento natural
  del reloj; el motor reescribe el reloj en cada frame.
- Se añadieron logs de inicio y fin de eventos y de resultados de spawn.

## Verificacion

El reporte más reciente sitúa el fallo en `CFont::RenderFontBuffer` y
`__rwD3D9Im2DRenderIndexedPrimitive`, mientras se procesa el buffer de texto
nativo. Se redujo el HUD visible a una sola línea corta por frame para limitar
el texto encolado; los detalles siguen disponibles en `timeloop_status.log` y
en la salida de depuración.

Un segundo crash reportó `CPopulation::AddPed` al crear el NPC en
`2740,-1190,8`, mientras el vehículo del demo estaba cerca de
`2498,-1661,14`. Para no invocar el creador de peds fuera del área activa, el
NPC ahora aparece junto al jugador. El rebobinado también tenía dos problemas:
una pulsación corta consumía sólo un snapshot y el evento seguía moviendo el
vehículo hacia delante. Una pulsación de `R` ahora activa una ráfaga de hasta
15 s a velocidad 5x, congela las actualizaciones de eventos y restaura la
posición/velocidad del vehículo y NPC del demo junto al jugador.

Esta versión no pretende rebobinar todavía todo el mundo de GTA SA: tráfico
aleatorio, peatones ajenos al demo, proyectiles y explosiones requieren un
sistema de captura/creación/destrucción del mundo independiente.

Comandos exactos:

```powershell
$env:PATH="$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo build --release
Copy-Item target\i686-pc-windows-msvc\release\timeloop_rewind_asi.dll `
  "D:\Grand Theft Auto San Andreas\timeloop_rewind_asi.asi"
```

Despues de ejecutar el juego se revisan:

- `D:\Grand Theft Auto San Andreas\timeloop_status.log`
- `D:\Grand Theft Auto San Andreas\timeloop_save.json`

La prueba pendiente es confirmar dentro del juego que el vaciado del buffer de
fuentes no vuelve a provocar el crash. Si persiste, desactivar temporalmente
el render CFont y mover el HUD a una fase segura de render será el siguiente
paso de diagnóstico.
