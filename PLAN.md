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

---

## Lotes propuestos (en orden de ejecución)

Cada lote se valida localmente con `cargo check --target x86_64-pc-windows-msvc --all-targets` y `cargo clippy --target x86_64-pc-windows-msvc --all-targets` (0 warnings) antes de pasar al siguiente.

### Lote 1 · Bugs funcionales de Ajustes, UX y ciclo de sesión
**Archivos:** `src/app.rs`, `src/audio.rs`, `src/perf.rs`, `src/app/audio_ui.rs`, `src/app/main_ui.rs`, `src/app/overlay_ui.rs`

- **F35:** Copiar `c.recording_bitrate_kbps = new.recording_bitrate_kbps;` en `apply_settings` + test unitario.
- **F16:** Con `multi_track_audio` apagado, ocultar la fila `"Pistas"` y asegurar que todo canal de salida entre en Track 1 al mezclar independientemente de su máscara.
- **F17 + F36:** En `AdaptiveBitrate::new`, permitir `floor_kbps <= target_kbps` cuando `target_kbps < 1000`. Inicializar/reiniciar `self.adaptive` y `self.last_stream_drops` al arrancar/detener transmisión aunque ya exista una sesión activa.
- **F37:** Re-registrar atajos en `close_settings` cuando `hotkeys` cambió durante una sesión activa (y no marcar `hotkeys_bound = true` si `self.hotkeys.is_none()`).
- **F38 + F40 + F41:** Llamar `show_window(ctx)` al pedir confirmación en tirita oculta/minimizada (`F38`); limpiar `asking_to_end` en `finish_stop_streaming` y chequear `view.streaming` en `draw_controls` (`F40`); distinguir `Reconnecting` de `Failed` en `session_troubles` (`F41`).
- **F32 + F44 + F45 + F46:** Agregar número de secuencia a `Status` (`F32`); conservar/loguear error de captura al terminar el guardado (`F44`); separar el estado "MSI descargado con sesión activa" sin romper el filtro ni tests de `Updating::Failed` (`F45`); mostrar el motivo real (`cbr`/`keyframe_secs`) en `StreamConflict` (`F46`).

### Lote 2 · Persistencia, configuración y atajos
**Archivos:** `src/config.rs`, `src/scene.rs`, `src/camera.rs`, `src/app.rs`, `src/win/hotkeys.rs`

- **F47:** Deserializar `stream`, `twitch`, `hotkeys` y `scenes` campo por campo en `Config::parse` para que un campo interno inválido no descarte claves, tokens ni escenas completas.
- **F50:** Distinguir `ErrorKind::NotFound` de otros errores de E/S en `load_from` y `save_to` para no sobrescribir `settings.json` ni limpiar `last_recording` ante un fallo transitorio de lectura.
- **F43:** Mantener la limpieza previa contra bucles de crash en `recover_last_recording`, pero ante errores no definitivos (excluyendo `NotFound`) restaurar pendiente / avisar al usuario.
- **F55 + F56 + F57:** Preservar `crop` en `Scene::apply_vertical_layout` (`F55`); clampar `WebcamItem.place` y `fill` en `scene::within_range` y usar `saturating_add` en `overlay_rect` (`F56`); usar `checked_add` / menor id libre para `extra_targets` y garantizar en `within_range` el invariante de capacidad sin romper `target_mut` (`F57`).
- **F52 + F53 (parcial):** Exigir `Ctrl`/`Alt` o tecla de función en `win/hotkeys.rs::parse` (`F52`) y agregar el mapeo `Key::Menu => Some(Code::ContextMenu)` (`F53`).

### Lote 3 · Escenas, captura, cámara, compositor y audio (Windows)
**Archivos:** `src/scene.rs`, `src/camera.rs`, `src/audio.rs`, `src/win/audio.rs`, `src/win/capture.rs`, `src/win/compositor.rs`, `src/win/encoder.rs`, `src/win/sys.rs`

- **F1 + F49:** Si una región elegida queda completamente fuera de la fuente (`fit == None`), mostrar negro/vacío con aviso en barra de estado para nunca exponer el resto de la ventana por privacidad (`F1`); llevar `stretch_16_9` explícito a `DrawLayer` en vez de deducirlo de `Fit::Stretch` (`F49`).
- **F22:** En `switch_source`, arrancar la nueva captura antes de descartar la anterior (o restaurar/reportar error si falla) y no terminar la sesión con `StopReason::Ended` si la ventana nueva ya estaba cerrada.
- **F23 + F24:** Disparar el hook `close` (`source.Shutdown()`) en un hilo de limpieza desde `Drop` y `give_up` (`F23`); reiniciar `camera.tries` solo tras varios segundos continuos de cuadros (`F24`).
- **F18 + F19 + F20 + F21:** En WASAPI, reintentar indefinidamente solo ante "sin dispositivo por defecto" y reportar errores persistentes (`F18`); fijar `encoder_ready` recién después de guardar `shared.encoder` y acotar la cola de audio del encoder (`F19`); detectar fallo/muerte del monitor en dispositivo elegido para permitir reconexión y no silenciar error de spawn (`F20`); alimentar/resetear el estado de `ChannelDsp` en `silent()` (`F21`).
- **F25 + F26 + F27 + F28 + F29 + F30 + F31:** Respetar `desc.Format` en `across_cards` y `upload_capture` (`F25`); cortar/avisar tras N fallos consecutivos de `push_capture` (`F26`); propagar errores reales de `GetData` en `snapshot` y manejar timeout sin abortar por un pico único (`F27`); no subir `version` ni dejar texturas huérfanas si `Stage`/`set_composition` falla (`F28`); usar espera acotada `STOP_WAIT` en el rollback de `Encoder::create` (`F29`); validar `SetWindowsHookExW` y `SetWindowRgn` liberando el `HRGN` en error (`F30`); guard de `shut_down(&controller)` en `capture_window` y chequear `SetTimer == 0` (`F31`).

### Lote 4 · Red y media: Twitch, RTMP, Muxer y Updater
**Archivos:** `src/twitch.rs`, `src/rtmp.rs`, `src/media.rs`, `src/update.rs`, `src/win/sys.rs`

- **F2 + F3 + F6 + F10 + F11 + F12:** Leer y respetar `expires_in` para renovar con margen (`F3`); no avanzar `checked` ni ignorar `Passing` cuando `renew()` falla (`F2`); intentar `renew()` una vez ante `authorization_revoked` (`F3`); agregar `connect_timeout` y chequeos de `stopped()` en `connect_wss`/`follow` (`F6`, `F10`); persistir tokens renovados sin depender de que el receptor siga vivo ni bloquear `Drop` (`F11`); ampliar tolerancia y chequeo de `stopped()` en `sign_in` (`F12`).
- **F4 + F9:** Reutilizar `is_fatal_status` y buscar en `vals.iter().skip(2)` en `wait_for_publish_start` (`F4`); validar `payload.len() <= 0xFF_FFFF` en `send_chunked` (`F9`).
- **F5 + F7 + F8 + F15:** Drenar `held_audio` en el `Err(_)` de `next_part` (`F5`); rastrear última marca escrita por pista para descartar audio regresivo (`F7`); acotar `pending_audio` en `resuming` y cortar por plazo sin corromper timestamps (`F8`); cachear `video_codec_data` y enviarlo al fijar `video_format` y en `add_stream` (`F15`).
- **F13:** Encadenar con `&&` o verificar salida de `msiexec` en `install_and_restart`, validar error de spawn y usar ruta controlada para el MSI descargado.

### Lote 5 · Pulido de UI, I8/I9 e Inconsistencias
**Archivos:** `src/app/*`, `src/audio.rs`, `src/win/audio.rs`, `src/overlay.rs`, `src/win/encoder.rs`, comentarios varios

- **UI / UX:** `F33` (texto correcto en reposo sin romper `warnings()`), `F34` (manijas en Texto y Alertas), `I11` (listar codificadores H.264 en Transmisión), `I12` (unificar permiso de cambiar cursor en sesión), `I13` (`tr!` en `"Stream error"` y `"LIVE"`), `I14` (unificar "Juego"/"Audio de la PC"), `I15` (limpiar clave al cambiar servicio extra y "Mostrar" independiente), `I16` (no pisar nombre personalizado de capa), `I17` (vista previa de archivo con la escena viva), `I18` (`160.0 * scale(ui)`), `I19` (recomputar `id` en filtros al cambiar de canal), `I22` (validar todas las cuentas extra antes de salir al aire), `I23` (mensaje de error de `start_session` acorde al modo), `I24` (actualizar `saved_settings` tras `apply_settings`), `I25` (doc y reintento de `capture_excluded`), `I4` (recargar imágenes si cambian en disco o al reelegirlas).
- **Audio y WASAPI (incluidos):**
  - `I8`: pasar el monitoreo por `DelayLine`, `Ducker` y `Limiter` para que coincida con lo grabado.
  - `I9`: mover la enumeración WASAPI (`list_devices` y `default_output`) a un hilo no bloqueante con actualización por canal y reporte de error.
- **Defensa extra, tipos y docs:** `I20` (acotar `Com<T>`), `I6` (logueo de errores de protocolo RTMP/Twitch), `F39`, `F42`, `F51` (orden de `tray.update` tras `stream_upkeep`), `F54`, y limpieza de docs (`I5`, `I7`, `I10`, `I21`, `I26`).

### Lote 6 · Limpieza de código muerto y restos de Linux
**Archivos:** `src/capture.rs`, `src/app.rs`, `src/config.rs`, `src/perf.rs`, `src/rtmp.rs`, `src/win/*`, `build.rs`

- `R1`–`R12` e `I1`–`I3`: quitar camino CPU muerto de `capture.rs`, `#[cfg_attr(windows, allow(dead_code))]` y ramas `cfg!(windows)` constantes, comentarios de Linux/Flatpak/Font Browser, stubs vacíos en `src/win/`, visibilidad `pub` innecesaria en `rtmp.rs`, indentación de `capture.rs`, y retirar `Config::profile` (manteniendo tolerancia al leer `settings.json` viejos).

---

## Decisiones confirmadas (pendiente de luz verde para ejecutar)

1. **Alcance:** **Todo incluido** — Lotes 1 a 6 completos más `I8` (monitor con `DelayLine`, `Ducker` y `Limiter`) e `I9` (enumeración WASAPI asíncrona sin bloquear la UI).
2. **F16 (pistas con multipista apagado):** Ocultar la fila `"Pistas"` cuando `multi_track_audio` está apagado y mezclar todos los canales activos en Track 1 independientemente de su máscara.
3. **F1 (región fuera de una ventana achicada):** Mostrar negro/vacío con aviso en barra de estado para nunca exponer el resto de la ventana por privacidad.
4. **Commits:** Un commit por lote en la rama `revision`, cada uno verificado con `cargo check` y `cargo clippy` para `x86_64-pc-windows-msvc --all-targets`.
