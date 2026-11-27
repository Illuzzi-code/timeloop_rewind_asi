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

La prueba pendiente es confirmar que no aparece una nueva salida al crash a los
10 segundos cuando inicia el vehiculo.
