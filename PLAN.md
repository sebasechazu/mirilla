# Plan de correcciones — Auditoría `REVISION.md`

Este plan ordena los **95 ítems** de [REVISION.md](REVISION.md) tras verificarlos uno por uno contra el código actual (`main` `c279199` / rama `revision`).

## Resumen de la verificación previa

| Resultado | Cantidad | Ítems |
| --- | :---: | --- |
| **Confirmados tal cual** | 64 | El resto de `REVISION.md` sin nota de excepción |
| **Confirmados con matiz / alerta técnica** | 24 | `F7, F8, F10, F11, F12, F13, F15, F19, F23, F27, F31, F33, F43, F45, F54, F57`, `I4, I6, I9, I13, I22, I26`, `R1, R4` |
| **Exagerados** | 5 | `F9, F39, F42, F51, F53` |
| **Descartados (no se implementan)** | 2 | **`F14`** (premisa errónea: `defragment` ya convierte `moof` a `free`), **`F48`** (falso positivo: rompería `AltRight`/AltGr como push-to-talk en teclados en español) |

> **Trampas evitadas respecto a las direcciones originales de `REVISION.md`:**
> - **F31:** `ID3D11Multithread::SetMultithreadProtected(true)` devuelve el estado *anterior* (`false` en todo contexto nuevo), **no** un código de error. No se debe fallar por ese retorno.
> - **F23 / F11:** No llamar `source.Shutdown()` ni `join()` de forma síncrona dentro de `Drop` en el hilo de UI; hacerlo fuera del hilo de UI para no congelar la ventana.
> - **F33:** `warnings()` solo se renderiza en reposo (`!moment.on`); no resetear `capture_hidden_ok = true` al terminar la sesión o el aviso queda muerto.
> - **F57:** No rechazar inserciones en `ensure_destinations` sin proteger `target_mut`, cuyo `None` pisa el destino principal.
> - **F8 / F15 / F27 / F45:** Cada uno se corrige respetando sus invariantes de timestamps, primer keyframe, picos transitorios de GPU y tests existentes.

> **Trampas encontradas al revisar este plan contra el código** (lectura, sin ejecutar en Windows):
> - **F22:** Windows no permite que un proceso duplique dos veces la misma pantalla. Si la fuente nueva es el mismo monitor (pasa al cambiar "Capturar el cursor" en vivo, `src/app/scene_ui.rs:1191`), arrancarla antes de soltar la vieja hace fallar `Duplication::start`, y `start_capture` (`src/win/capture.rs:972`) cae en silencio a WGC, que congela los juegos en pantalla completa exclusiva.
> - **F13:** Con `&&`, si `msiexec` falla o devuelve 3010 (instalado, falta reiniciar), Mirilla no se vuelve a abrir. No usar `&&`.
> - **F37:** El test `hotkeys_stay_registered_while_settings_are_locked` (`src/app.rs:3815`) usa `hotkeys: None` y espera `hotkeys_bound == true`. No cambiar esa asignación.
> - **F2:** `check_session` corre en cada vuelta del bucle de lectura, también con cada mensaje del chat. Sin pausa entre intentos, cada vuelta haría hasta dos pedidos HTTP que bloquean la lectura.
> - **F18:** Al desenchufar el dispositivo por defecto, el error suele ser "dispositivo invalidado", no "sin dispositivo por defecto". Reintentar solo ante el segundo rompe la recuperación que hoy funciona.
> - **F54 / R8:** `F54` necesita `take_unassigned`, que `R8` señala como stub vacío. No borrarlo en la limpieza.

---

## Lotes propuestos (en orden de ejecución)

**Validación de cada lote** (los tres pasos, antes de pasar al siguiente):

1. **Local:** `cargo check` y `cargo clippy` con `--locked --target x86_64-pc-windows-msvc --all-targets` (0 warnings). Esto **compila** las 385 pruebas, pero no las ejecuta: en Linux no se pueden correr.
2. **CI de Windows:** `cargo test --locked` y el resto del workflow en verde. La CI no corre con un push a `revision`: hace falta un PR (en borrador desde el primer lote) o lanzarla a mano (`workflow_dispatch`).
3. **A mano en Windows:** lo que la CI no puede comprobar, según la lista de [Pruebas manuales](#pruebas-manuales-en-windows).

Además, como pide [CONTRIBUTING.md](CONTRIBUTING.md): prueba unitaria para todo lo que se pueda probar sin pantalla ni dispositivos, una línea en `CHANGELOG.md` (sección *Sin publicar*) para lo que se note al usar la app, textos con `tr!`, y sin rustfmt.

### Lote 0 · Lo que expone o pierde datos del usuario
**Archivos:** `src/scene.rs`, `src/config.rs`, `src/app.rs`, `src/audio.rs`, `src/app/audio_ui.rs`, `src/app/scene_ui.rs`, `src/win/capture.rs`, `src/win/compositor.rs`

- **F1 + F49:** Si de la región elegida no queda nada utilizable (`fit == None`), no dibujar la capa (negro) y avisar en la barra de estado, para nunca exponer el resto de la ventana (`F1`). A tener en cuenta:
  - `fit` también da `None` cuando quedan menos de 16 px (`Region::MIN`), no solo con la región completamente fuera.
  - `effective_crop` devuelve un `Crop` y no puede expresar "no dibujar nada": cambiarlo a `Option<Crop>` (o equivalente) y adaptar `src/win/compositor.rs:457` y `src/app/scene_ui.rs:971`. El fondo desenfocado (`blur_fill`) tampoco se dibuja.
  - Distinguir "sin región" de "región que no cabe": sin región se sigue mostrando la fuente entera.
  - Si la sesión arranca así, `landscape_canvas` usa el tamaño de la región con lados pares si es un lienzo válido, y si no, el de la fuente: solo cambia el tamaño, nunca lo que se dibuja.
  - Llevar `stretch_16_9` explícito a `DrawLayer` en vez de deducirlo de `Fit::Stretch` (`F49`; toca la misma función).
- **F47:** Deserializar `stream`, `twitch`, `hotkeys` y `scenes` campo por campo en `Config::parse` para que un campo interno inválido no descarte claves, tokens ni escenas completas.
- **F50:** Distinguir `ErrorKind::NotFound` de otros errores de E/S en `load_from` y `save_to`. Si falla la lectura **inicial**, recordarlo en `Config` (campo que no se serializa) y no guardar mientras siga así: aunque después el archivo se pueda leer, la memoria tiene los valores por defecto y los pisaría. Avisar al usuario. En `save_to`, una lectura fallida devuelve error sin escribir ni tocar `last_recording`.
- **F35:** Copiar `c.recording_bitrate_kbps = new.recording_bitrate_kbps;` en `apply_settings` + test unitario.
- **F16:** Con `multi_track_audio` apagado, ocultar la fila `"Pistas"` y asegurar que todo canal de salida entre en Track 1 al mezclar independientemente de su máscara. No modificar la máscara guardada, y seguir respetando `monitor.output()`.
- **F22:** En `switch_source`, elegir el orden según la fuente:
  - **Mismo monitor que la captura actual:** soltar primero la vieja y arrancar la nueva; si falla, intentar volver a la fuente y el cursor anteriores.
  - **Cualquier otro caso:** arrancar la nueva antes de soltar la vieja, sin que las dos dibujen a la vez en el lienzo.
  - Si no se pudo recuperar ninguna, avisar y dejar un estado que la sesión reconozca, en vez de seguir muda con `control: None`.
  - Una ventana nueva que ya estaba cerrada se informa como error y no termina la sesión con `StopReason::Ended`.

### Lote 1 · Bugs funcionales de Ajustes, UX y ciclo de sesión
**Archivos:** `src/app.rs`, `src/perf.rs`, `src/app/settings_ui.rs`, `src/app/main_ui.rs`, `src/app/overlay_ui.rs`

- **F17 + F36:** En `AdaptiveBitrate::new`, permitir `floor_kbps <= target_kbps` cuando `target_kbps < 1000`. Inicializar/reiniciar `self.adaptive` y `self.last_stream_drops` al arrancar/detener transmisión aunque ya exista una sesión activa.
- **F37:** Re-registrar atajos en `close_settings` cuando `hotkeys` cambió durante una sesión activa. Dejar `hotkeys_bound` como está: un test existente depende de eso (ver trampas).
- **F38 + F40 + F41:** Llamar `show_window(ctx)` al pedir confirmación en tirita oculta/minimizada (`F38`); limpiar `asking_to_end` en `finish_stop_streaming` y chequear `view.streaming` en `draw_controls` (`F40`); distinguir `Reconnecting` de `Failed` en `session_troubles` (`F41`).
- **F32 + F44 + F45 + F46:** Agregar número de secuencia a `Status` (`F32`); conservar/loguear error de captura al terminar el guardado (`F44`); separar el estado "MSI descargado con sesión activa" sin romper el filtro ni tests de `Updating::Failed` (`F45`); mostrar el motivo real (`cbr`/`keyframe_secs`) en `StreamConflict` (`F46`).

### Lote 2 · Persistencia, configuración y atajos
**Archivos:** `src/config.rs`, `src/scene.rs`, `src/camera.rs`, `src/app.rs`, `src/win/hotkeys.rs`

- **F43:** Mantener la limpieza previa contra bucles de crash en `recover_last_recording`, pero ante errores no definitivos restaurar el pendiente y avisar. Son definitivos `NotFound` (sin aviso) e `InvalidData` / `UnexpectedEof` (archivo dañado: avisar una sola vez y no restaurar, o el aviso volvería en cada arranque).
- **F55 + F56 + F57:** Preservar `crop` en `Scene::apply_vertical_layout` (`F55`); clampar `WebcamItem.place` y `fill` en `scene::within_range` y usar `saturating_add` en `overlay_rect` (`F56`); usar `checked_add` / menor id libre para `extra_targets` y garantizar en `within_range` el invariante de capacidad sin romper `target_mut` (`F57`).
- **F52 + F53 (parcial):** Exigir `Ctrl`/`Alt` o tecla de función en `win/hotkeys.rs::parse` (`F52`) y agregar el mapeo `Key::Menu => Some(Code::ContextMenu)` (`F53`).

### Lote 3 · Escenas, captura, cámara, compositor y audio (Windows)
**Archivos:** `src/scene.rs`, `src/camera.rs`, `src/audio.rs`, `src/win/audio.rs`, `src/win/capture.rs`, `src/win/compositor.rs`, `src/win/encoder.rs`, `src/win/sys.rs`

- **F23 + F24:** Disparar el hook `close` (`source.Shutdown()`) en un hilo de limpieza desde `Drop` y `give_up` (`F23`); reiniciar `camera.tries` solo tras varios segundos continuos de cuadros (`F24`).
- **F18 + F19 + F20 + F21:** En WASAPI, seguir reintentando siempre cuando se usa el dispositivo por defecto, y reportar el último error tras varios fallos seguidos; limpiar el aviso al recuperarse (`F18`); fijar `encoder_ready` recién después de guardar `shared.encoder` y acotar la cola de audio del encoder (`F19`); detectar fallo/muerte del monitor en dispositivo elegido para permitir reconexión y no silenciar error de spawn (`F20`); alimentar/resetear el estado de `ChannelDsp` en `silent()` (`F21`).
- **F25 + F26 + F27 + F28 + F29 + F30 + F31:** Respetar `desc.Format` en `across_cards` y `upload_capture` (`F25`); cortar/avisar tras N fallos consecutivos de `push_capture` (`F26`); propagar errores reales de `GetData` en `snapshot` y manejar timeout sin abortar por un pico único (`F27`); no subir `version` ni dejar texturas huérfanas si `Stage`/`set_composition` falla (`F28`); usar espera acotada `STOP_WAIT` en el rollback de `Encoder::create` (`F29`); validar `SetWindowsHookExW` y `SetWindowRgn` liberando el `HRGN` en error (`F30`); guard de `shut_down(&controller)` en `capture_window` y chequear `SetTimer == 0` (`F31`).

### Lote 4 · Red y media: Twitch, RTMP, Muxer y Updater
**Archivos:** `src/twitch.rs`, `src/rtmp.rs`, `src/media.rs`, `src/update.rs`, `src/win/sys.rs`

- **F2 + F3 + F6 + F10 + F11 + F12:** Leer y respetar `expires_in` para renovar con margen (`F3`); si `renew()` falla con `Passing`, agendar el próximo intento con pausa creciente (`pause_after`, con un contador propio: `failures` se reinicia al suscribirse) en vez de esperar una hora o reintentar en cada vuelta del bucle (`F2`); intentar `renew()` una vez ante `authorization_revoked` (`F3`); agregar `connect_timeout` y chequeos de `stopped()` en `connect_wss`/`follow` (`F6`, `F10`); persistir tokens renovados sin depender de que el receptor siga vivo ni bloquear `Drop` (`F11`); ampliar tolerancia y chequeo de `stopped()` en `sign_in` (`F12`).
- **F4 + F9:** Reutilizar `is_fatal_status` y buscar en `vals.iter().skip(2)` en `wait_for_publish_start` (`F4`); validar `payload.len() <= 0xFF_FFFF` en `send_chunked` (`F9`).
- **F5 + F7 + F8 + F15:** Drenar `held_audio` en el `Err(_)` de `next_part` (`F5`); rastrear última marca escrita por pista para descartar audio regresivo (`F7`); acotar `pending_audio` en `resuming` y cortar por plazo sin corromper timestamps (`F8`); cachear `video_codec_data` y enviarlo al fijar `video_format` y en `add_stream` (`F15`).
- **F13:** Mantener `&` para que Mirilla se reabra siempre. Antes de instalar, anotar la versión esperada; al arrancar, si la versión que corre es anterior, avisar que la actualización no se completó (o que falta reiniciar Windows) y no borrar el MSI en silencio. Validar el error de spawn en `run_pending_install`, bajar el MSI a una subcarpeta propia con nombre único y volver a comprobar su SHA-256 si se reutiliza.

### Lote 5 · Pulido de UI e inconsistencias
**Archivos:** `src/app/*`, `src/overlay.rs`, `src/win/encoder.rs`, comentarios varios

- **UI / UX:** `F33` (texto correcto en reposo sin romper `warnings()`), `F34` (manijas en Texto y Alertas), `I11` (listar codificadores H.264 en Transmisión), `I12` (unificar permiso de cambiar cursor en sesión), `I13` (`tr!` en `"Stream error"` y `"LIVE"`), `I14` (unificar "Juego"/"Audio de la PC"), `I15` (limpiar clave al cambiar servicio extra y "Mostrar" independiente), `I16` (no pisar nombre personalizado de capa), `I17` (vista previa de archivo con la escena viva), `I18` (`160.0 * scale(ui)`), `I19` (recomputar `id` en filtros al cambiar de canal), `I22` (validar todas las cuentas extra antes de salir al aire), `I23` (mensaje de error de `start_session` acorde al modo), `I24` (actualizar `saved_settings` tras `apply_settings`), `I25` (doc y reintento de `capture_excluded`), `I4` (recargar imágenes si cambian en disco o al reelegirlas).
- **Defensa extra, tipos y docs:** `I20` (acotar `Com<T>`), `I6` (logueo de errores de protocolo RTMP/Twitch), `F39`, `F42`, `F51` (orden de `tray.update` tras `stream_upkeep`), `F54` (avisar por `take_unassigned`, que pasa a tener uso real), y limpieza de docs (`I5`, `I7`, `I10`, `I21`, `I26`).

### Lote 6 · Monitoreo y enumeración de audio
**Archivos:** `src/audio.rs`, `src/dsp.rs`, `src/win/audio.rs`, `src/app.rs`, `src/app/audio_ui.rs`

Va aparte del pulido porque cambia audio en tiempo real y necesita prueba a mano.

- **I8:** Pasar el monitoreo por `DelayLine`, `Ducker` y `Limiter` para que coincida con lo grabado. Usar estado propio, sin compartir el del mixer: el monitor corre con otro reloj y también funciona sin sesión. El ducking necesita el nivel del micrófono aunque el micrófono no se monitoree. Tener en cuenta que un desfase configurado hace que el usuario se escuche con ese retraso.
- **I9:** Mover la enumeración WASAPI (`list_devices` y `default_output`) a un hilo no bloqueante con actualización por canal y reporte de error. Mientras llega la lista, conservar la anterior y no tratar el dispositivo elegido como ausente.

### Lote 7 · Limpieza de código muerto y restos de Linux
**Archivos:** `src/capture.rs`, `src/app.rs`, `src/config.rs`, `src/perf.rs`, `src/rtmp.rs`, `src/win/*`, `build.rs`

- `R1`–`R12` e `I1`–`I3`: quitar camino CPU muerto de `capture.rs`, `#[cfg_attr(windows, allow(dead_code))]` y ramas `cfg!(windows)` constantes, comentarios de Linux/Flatpak/Font Browser, stubs vacíos en `src/win/` (**salvo `take_unassigned`**, que usa `F54`), visibilidad `pub` innecesaria en `rtmp.rs`, indentación de `capture.rs`, y retirar `Config::profile` (manteniendo tolerancia al leer `settings.json` viejos).

---

## Pruebas manuales en Windows

| Lote | Qué probar |
| :---: | --- |
| 0 | Achicar una ventana con región hasta que no quepa: negro y aviso, nunca la ventana entera. Grabando: cambiar entre monitor, ventana y escena sin captura; cambiar el cursor en el mismo monitor con un juego en pantalla completa exclusiva; elegir una ventana recién cerrada. |
| 1 | Cambiar un atajo grabando. Sumar la transmisión a una grabación en curso con bitrate adaptable. Detener con la tirita oculta. |
| 2 | Arrancar con `settings.json` bloqueado por otro programa: avisa y no lo pisa (cubre `F50`, del lote 0). |
| 3 | Desenchufar y enchufar micrófono, salida por defecto y monitor elegido. Cámara que se cuelga, y cerrarla sin que se congele la ventana. |
| 4 | Cortar la red durante una transmisión con chat. Transmitir más de cuatro horas. Actualización que falla y actualización normal: Mirilla se reabre en las dos. Pausar y reanudar rápido; grabación en partes. |
| 5 | Recorrer Ajustes, Propiedades y Filtros en español e inglés, con la interfaz a más de 100 %. |
| 6 | Escucharse con desfase, con ducking y con dos canales fuertes. Abrir Ajustes con un dispositivo Bluetooth apagado. |
| 7 | Grabar y transmitir una vez de punta a punta. |

---

## Decisiones confirmadas (pendiente de luz verde para ejecutar)

> Tras la revisión los lotes pasaron de 6 a 8 (0 a 7). El alcance es el mismo: los 93 ítems a implementar.

1. **Alcance:** **Todo incluido** — Lotes 0 a 7 completos, incluidos `I8` (monitor con `DelayLine`, `Ducker` y `Limiter`) e `I9` (enumeración WASAPI asíncrona sin bloquear la UI).
2. **F16 (pistas con multipista apagado):** Ocultar la fila `"Pistas"` cuando `multi_track_audio` está apagado y mezclar todos los canales activos en Track 1 independientemente de su máscara.
3. **F1 (región fuera de una ventana achicada):** Mostrar negro/vacío con aviso en barra de estado para nunca exponer el resto de la ventana por privacidad.
4. **Commits:** Un commit por lote en la rama `revision`, cada uno verificado con los tres pasos de validación de arriba.

## Propuestas a confirmar

1. **PR en borrador** de `revision` desde el lote 0, para que la CI de Windows ejecute las pruebas en cada push.
2. **Lote 7 (limpieza) en su propia rama y PR**, para no mezclarlo con arreglos. `CONTRIBUTING.md` pide un solo tema por PR; esto cambiaría la decisión 4 solo para ese lote.
3. **Publicación:** cada push a `main` publica una versión, así que unir `revision` recién con las pruebas manuales hechas.
