# Revisión de código — Mirilla

Fecha: 2026-12-26 · Rama: `main` (`c279199`) · Alcance: `src/` completo (35.522 líneas), más `build.rs`, `installer/` y `fuzz/`.

Método: `cargo check` y `cargo clippy` para `x86_64-pc-windows-msvc` con todos los targets (salen **0 warnings**); lectura de los módulos, los grandes por revisores de solo lectura que no compilaron nada; y verificación mía de cada hallazgo contra el código actual y sus call sites antes de anotarlo. Los hallazgos están clasificados por severidad; cada uno dice qué lo dispara y qué pasa. Al final están los hallazgos que se descartaron al verificarlos y por qué.

> Estado: informe completo. Todos los módulos de `src/` están revisados y sus hallazgos están volcados acá. Lo que no hubo es ejecución real en Windows: los disparadores están razonados sobre el código, no reproducidos.

> **Segunda verificación (2026-12-26):** se verificaron contra el código actual los 95 ítems del informe (57 fallas, 26 inconsistencias, 12 reminiscencias).
> - **Confirmados tal cual (64):** todos los ítems que no llevan nota de verificación abajo.
> - **Confirmados con matiz o alerta en la dirección propuesta (24):** F7, F8, F10, F11, F12, F13, F15, F19, F23, F27, F31, F33, F43, F45, F54, F57; I4, I6, I9, I13, I22, I26; R1, R4.
> - **Exagerados (5):** F9, F39, F42, F51, F53.
> - **Descartados / premisa incorrecta (2):** F14, F48.

## Fallas

### F1 · Media · La región que ya no cabe se graba como la fuente entera, sin avisar

`src/scene.rs:917-931` y `src/scene.rs:981-990`

El recorte de la región lo hace `DrawLayer::effective_crop`: si `region.fit(texture)` devuelve `None` cae al `Crop` vacío, o sea **la fuente completa**. Lo mismo `Composition::landscape_canvas`, que devuelve el lienzo de la fuente entera.

- **Disparador:** una fuente con región elegida (una ventana, por ejemplo) que se achica hasta que la región empieza fuera de la fuente. `Region::fit` devuelve `None` cuando `x >= w` o `y >= h` (`src/config.rs:324-331`).
- **Impacto:** la grabación y la transmisión pasan a mostrar la ventana entera, incluido lo que la región dejaba afuera, sin error ni aviso. El único lugar del proyecto que contempla ese caso es `capture::recorded_area` (`src/capture.rs:24-36`), que en Windows no llama nadie, y su test `a_region_that_no_longer_fits_is_refused_not_dropped` (`src/capture.rs:305-312`) sigue pasando porque prueba la función muerta.
- **Dirección:** en `effective_crop` y `landscape_canvas`, cuando hay región y `fit` da `None`, avisar o recortar a lo que queda, en vez de caer a la fuente entera.

### F2 · Media · Un fallo transitorio al renovar el token de Twitch deja el token vencido hasta una hora

`src/twitch.rs:753-760` y `src/twitch.rs:870`

`check_session` avanza `self.checked` **antes** de intentar la renovación. Si `whose()` da 401 y `renew()` falla por red o por un 503, devuelve `Err(Trouble::Passing)`, y en `listen` eso se descarta porque solo se mira `Err(Trouble::SignedOut)`.

- **Disparador:** un corte de red o un error de Twitch justo en el chequeo horario.
- **Impacto:** el token de acceso queda vencido con la WebSocket abierta y no se vuelve a intentar hasta el próximo chequeo, una hora después. El chat y las alertas se caen, y cuando Twitch manda la revocación la app cierra la sesión y el usuario tiene que reconectar a mano en mitad de la transmisión.
- **Dirección:** no avanzar `checked` cuando la renovación falla, o tratar `Passing` como `Dropped` para reconectar con pausa.

### F3 · Media · La renovación no mira cuándo vence el token

`src/twitch.rs:627`, `src/twitch.rs:752-760` y `src/twitch.rs:896-899`

`CHECK_EVERY` es una hora fija medida desde que arrancó el worker, y el `expires_in` que devuelve Twitch en `read_tokens` se ignora. Los tokens duran unas cuatro horas, así que el chequeo cae en cualquier punto del ciclo: siempre hay una ventana de hasta una hora con el token vencido. Además, ante `authorization_revoked` la app responde `End::SignedOut` sin intentar `renew()`.

- **Disparador:** una transmisión de más de cuatro horas, o una que arranca con un token emitido hace rato.
- **Impacto:** el chat y las alertas se caen y hay que reconectar la cuenta a mano.
- **Dirección:** guardar el `expires_in` y renovar con margen (30 a 60 minutos antes); ante la revocación, probar `renew()` una vez antes de rendirse.

### F4 · Media · Un rechazo del servidor al publicar se confunde con un timeout y se reintenta sin fin

`src/rtmp.rs:1295-1319` contra `src/rtmp.rs:644-646`

`wait_for_publish_start` solo reconoce `BadName`, `Failed`, `Rejected` y `Unauthorized`, mientras que `is_fatal_status` (la que se usa una vez en vivo) también considera `Denied`, `Forbidden`, `BadAuth` y `AuthFailed`. Además busca el código solo en `vals.get(3)`, mientras que `classify_live_message` recorre `vals.iter().skip(2)`.

- **Disparador:** el servidor contesta al `publish` con `NetStream.Publish.Denied` (clave inválida, por ejemplo).
- **Impacto:** el bucle sigue leyendo hasta que el socket agota el tiempo, así que el usuario ve "timed out" en lugar del motivo, y con `auto_reconnect` se reintenta para siempre. El mismo código, una vez en vivo, sí se trata como fatal.
- **Dirección:** reutilizar `is_fatal_status()` y `extract_status_description()` en `wait_for_publish_start`.

### F5 · Media · Si falla la creación de la parte siguiente, el audio retenido queda varado y se escribe fuera de orden al detener

`src/media.rs:316-327`, `src/media.rs:301-311` y `src/media.rs:608-615`

Cuando `Paced::create` de la parte siguiente falla, la rama `Err(_)` apaga `split_due` pero **no drena `held_audio`**. El audio nuevo pasa a escribirse directo, y los paquetes retenidos (hasta 10 s por las cuatro pistas) se escriben recién en `take_file`, al final.

- **Disparador:** grabación partida en partes, y que crear la parte siguiente falle (disco lleno, ruta que pasa de 260 caracteres al agregar `_partNN`, permisos).
- **Impacto:** esos paquetes llegan con marcas de tiempo anteriores al audio ya escrito. Media Foundation rechaza muestras fuera de orden, así que la grabación se marca como fallida al detener, o queda con audio solapado al final.
- **Dirección:** en la rama `Err(_)`, volcar `held_audio` en orden antes de devolver.

### F6 · Media-baja · La conexión WebSocket de Twitch no tiene timeout ni se puede cancelar

`src/twitch.rs:675-690` y `src/twitch.rs:697-699`

`connect_wss` usa `TcpStream::connect` sin timeout, y `follow` (el traspaso a la URL de `session_reconnect`) la llama de forma sincrónica mientras el socket viejo deja de leerse.

- **Disparador:** DNS lento o un host que descarta el SYN al conectar o al atender un `session_reconnect`.
- **Impacto:** el hilo del worker queda bloqueado minutos y el flag `stop` no lo corta. En el traspaso, el socket viejo se queda sin leer y Twitch lo cierra a los 30 segundos, con lo que se pierden eventos.
- **Dirección:** `connect_timeout` con resolución acotada, timeouts por etapa y chequeo de `stopped()` entre pasos.

### F7 · Baja · Audio de justo antes de la pausa que llega después del keyframe de reanudación se escribe hacia atrás

`src/media.rs:670-680`, `src/media.rs:558-565` y `src/media.rs:599`

`paused_from` es el fin del último video. El filtro de `write_shifted` descarta el audio en `paused_from..resumed_at`, así que el audio con marca anterior a `paused_from` que todavía venía en camino no entra en el rango y se escribe con el `skipped` ya actualizado.

- **Disparador:** pausar y reanudar dentro de la latencia del audio (unos 100 ms), por ejemplo un doble toque del atajo.
- **Impacto:** una muestra de audio con tiempo anterior a la última escrita; Media Foundation puede rechazarla y marcar la grabación como fallida.
- **Dirección:** descartar también lo que caiga por debajo de la última marca de audio escrita.
> **Verificación (Confirmado con matiz):** el seguimiento de última marca debe hacerse **por pista** (`Stream::Audio(track)`, hasta 4 pistas) y reiniciarse en `start_file` y `next_part`.

### F8 · Baja · Al reanudar no hay plazo si el codificador no entrega el keyframe pedido

`src/media.rs:558-565` y `src/media.rs:618-619`

`resuming` no se limpia hasta que llega un `packet.key`, y mientras tanto `pending_audio` crece sin tope. La espera por un corte de parte sí tiene un plazo de 10 s (`src/media.rs:612-615`) y la rama sin archivo uno de 1 s; la reanudación no tiene equivalente.

- **Disparador:** un codificador que ignora `CODECAPI_AVEncVideoForceKeyFrame` y además no respeta el `GOPSize` (`src/win/mf.rs:485` y `:620-624` ignoran ambos errores con `let _`).
- **Impacto:** la grabación queda congelada después de reanudar y la memoria crece hasta que el usuario detiene.
- **Dirección:** aplicar el mismo plazo que en `split_due`.
> **Verificación (Confirmado con matiz — cuidado con la dirección):** volcar `pending_audio` a `self.file` como hace `split_due` corrompería las marcas de tiempo porque `self.skipped` todavía no se actualizó, y reanudar video sin keyframe emitiría P-frames rotos. Conviene acotar `pending_audio` con `pop_front` (lo anterior a `resumed_at` igual se descarta en `write_shifted`) y/o fallar la grabación tras un plazo.

### F9 · Baja · Un mensaje RTMP saliente de más de 16 MB se trunca sin avisar

`src/rtmp.rs:1236-1249`

`send_chunked` escribe el largo del mensaje en 24 bits (`msg_len.to_be_bytes()[1..4]`) sin validar que entre.

- **Disparador:** un tag de video de más de 16.777.215 bytes. Con 25 Mbps y un GOP de 4 segundos, un keyframe tras un corte de escena puede llegar a eso.
- **Impacto:** el servidor desincroniza el chunk stream y corta la publicación sin explicación.
- **Dirección:** validar `payload.len() <= 0xFF_FFFF` y devolver error.
> **Verificación (Exagerado):** falta el chequeo de 24 bits, pero el disparador es matemáticamente imposible en CBR a 25.000 kbps (un GOP entero de 4 s pesa ~12,5 MB; un solo cuadro >16,77 MB excedería 134 Mbit). El check defensivo sigue siendo barato y sano.

### F10 · Baja · Un fallo al reconectar el WebSocket tira el socket viejo, que todavía servía

`src/twitch.rs:889-895`

Ante un `session_reconnect`, si `follow(&url)` falla una vez, se devuelve `End::Dropped` y el socket viejo se suelta al salir de `listen`.

- **Disparador:** una falla de red o de DNS durante el traspaso.
- **Impacto:** se pierden los eventos del hueco (Twitch no los reenvía) y el servidor cierra el viejo con 4004; además se re-suscribe desde cero.
- **Dirección:** ante el fallo, seguir leyendo el socket viejo y reintentar el traspaso con un tope.
> **Verificación (Confirmado con matiz):** soltar `ws` cierra el socket del lado del cliente (4004 solo ocurre si el socket viejo sigue abierto >30 s sin completar el traspaso). Reintentar `follow()` en forma síncrona sobre el mismo hilo seguiría bloqueando la lectura del socket viejo (hasta 15 s por intento más el TCP sin timeout de F6); conviene resolverlo junto con F6.

### F11 · Baja · `TwitchWorker` se suelta sin esperar al hilo, y una renovación en vuelo se pierde

`src/twitch.rs:370-374` y `src/twitch.rs:476-479`

El `Drop` solo pone el flag `stop`; `Link::say` ignora el error de `send`. `renew()` comprueba `stopped()` antes de pedir los tokens, pero si el flag se pone durante el pedido HTTP, el `TwitchEvent::Renewed` llega a un receptor ya cerrado y no se persiste.

- **Disparador:** cortar la transmisión mientras el worker está renovando el token.
- **Impacto:** el refresh token queda consumido y el guardado, viejo; la próxima renovación falla y la sesión se cierra. Un worker nuevo puede convivir con el viejo y renovar con el mismo refresh token.
- **Dirección:** esperar o cancelar el hilo al soltar el worker, y que la renovación no dependa de que alguien siga leyendo el canal.
> **Verificación (Confirmado con matiz — cuidado con la dirección):** hacer `join()` dentro de `Drop` bloquearía el hilo de interfaz (`src/app.rs:2025, 2459, 3079`) mientras `ws.read()` (5 s), `connect_wss` o HTTP esperan. Mejor persistir los tokens fuera del canal del worker y serializar renovaciones.

### F12 · Baja · `sign_in` desperdicia la autorización si `whose()` no responde en unos 4 segundos

`src/twitch.rs:603-614`

Tras obtener los tokens, `whose()` se reintenta tres veces con 2 segundos entre intentos. Si falla, se descartan los tokens y el código de dispositivo, que ya se consumió. El comentario de la línea 603 dice que el código no se debe desperdiciar, pero la ventana es de unos 4 segundos.
> **Verificación (Confirmado con matiz):** son 4 intentos en total con 3 esperas de 2 s (~6 s más latencia HTTP, no ~4 s). Además, si `link.stopped()` cambia durante `link.wait`, hace un intento extra de `whose()` antes de chequear `stopped()`.

### F13 · Baja · La actualización automática no comprueba si el MSI llegó a instalarse

`src/win/sys.rs:602-616` y `src/app.rs:538-540`

`install_and_restart` arma `cmd /d /c start "" /wait msiexec /i <msi> /passive & start "" <exe>`. El `&` ejecuta el segundo `start` pase lo que pase, y nadie mira el código de salida de `msiexec`.

- **Disparador:** una instalación que falla (por ejemplo, error 1618 porque ya hay otra instalación en curso, o un MSI corrupto).
- **Impacto:** Mirilla se reabre con la versión vieja y el MSI descargado se borra al arrancar (`src/app.rs:540`), así que la actualización se pierde sin aviso.
- **Detalle menor:** el MSI se baja a una ruta fija, `%TEMP%\mirilla-update.msi` (`src/update.rs:62-64`). Se verifica el SHA-256 en memoria antes de escribirlo, pero entre la escritura y la ejecución (que ocurre después de que Mirilla cierra) cualquier proceso del mismo usuario podría reemplazarlo.
> **Verificación (Confirmado con matiz):** `/passive` sí muestra el diálogo de error de Windows Installer si `msiexec` falla, y al reabrirse la versión vieja vuelve a detectar la actualización si `check_updates` está activo. Sigue siendo válido usar `&&` o un nombre único/subcarpeta controlada y validar el spawn en `run_pending_install`.

### F14 · Baja · Un aviso de recuperación falso para una grabación que terminó bien

`src/mp4.rs:662-671` y `src/app.rs:599-611`

Una grabación terminada es un MP4 fragmentado con el índice completo al final. `convert` entra por la rama `indexed`, marca las cajas viejas como relleno y devuelve `Ok(true)`, que `recover_last_recording` muestra como "Se recuperó la grabación interrumpida".

- **Disparador:** Mirilla se cierra sin guardar los ajustes después de terminar una grabación (cierre forzado, cierre de sesión de Windows), o un corte de luz justo después de terminar.
- **Impacto:** el archivo queda bien, pero el usuario ve un aviso de recuperación que no corresponde.
- **Dirección:** que `repair` devuelva un estado distinto cuando solo faltaba el relleno, o sincronizar también el relleno de los `moof` (`src/mp4.rs:612-616`).
> **Verificación (Descartado — premisa incorrecta):** al terminar una grabación normal, `src/win/mf.rs:1040` llama a `mp4::defragment`, que reemplaza todos los `moof` por `free`. En un cierre forzado o cierre de sesión posterior, `top.iter().any(|h| &h.kind == b"moof")` da `false` y `repair()` devuelve `Ok(false)` (cubierto por el test de `src/win/mf.rs:1320`). La rama `indexed` solo se alcanza ante un corte de energía/crash justo *en medio* de `pad()`, donde la conversión sí quedó interrumpida.

### F15 · Baja · Se piden los datos de códec de video a Media Foundation y se clonan en cada fotograma

`src/media.rs:577-583` (y `src/rtmp.rs:304-309`)

Por cada paquete de video, mientras haya una transmisión activa, se llama a `M::video_codec_data` (dos llamadas COM y un `Vec` nuevo) y se clona el resultado por cada destino, aunque el sink descarte todo si ya lo envió.

- **Impacto:** asignaciones y llamadas COM desperdiciadas en el hilo del encoder, a 60 o 120 fps.
- **Dirección:** guardar los datos junto al formato y reenviarlos solo al sumar un destino.
> **Verificación (Confirmado con matiz — cuidado con la dirección):** si un destino se agrega al inicio de la sesión antes del primer keyframe (`video_format` aún es `None`), enviarlo solo en `add_stream` lo rompería; debe enviarse tanto al poblar `video_format` por primera vez como en `add_stream`.

### F16 · Media · Un canal sin Track 1 marcada desaparece de la grabación aunque se grabe una sola pista

`src/audio.rs:154-159`, `src/audio.rs:679-689` y `src/app/audio_ui.rs:661-668`

Con `multi_track_audio` apagado (el valor por defecto), `output_tracks` devuelve `[0]`: solo se graba la Track 1. Pero `mix_block` suma a cada pista solo los canales cuya máscara incluye esa pista (`s.tracks.has(track)`), y `TrackMask::clamped` (`src/audio.rs:100-102`) solo recorta a cuatro bits: no fuerza la Track 1. Los cuatro casilleros de "Pistas" se pueden editar siempre, incluso con multipista apagado.

- **Disparador:** multipista apagado y el usuario desmarca la Track 1 de un canal (por ejemplo, para sacar una aplicación de la transmisión).
- **Impacto:** ese canal queda mudo en la grabación y en la transmisión, sin error ni aviso, mientras la interfaz sigue mostrando su nivel.
- **Dirección:** con multipista apagado, forzar que todo canal que se escuche entre en la Track 1, o normalizar la máscara en `clamped`/`within_range`.

### F17 · Media · El bitrate adaptable no hace nada con bitrates por debajo de 1000 kbps

`src/perf.rs:92-94` y `src/perf.rs:115-120`

El piso queda en `ADAPTIVE_MIN_KBPS` (1000, `src/perf.rs:14`) aunque el objetivo sea menor: `(target * 0.45).max(1000).min(target.max(1000))` da 1000 para cualquier `target` de 500 a 999. Después, `on_congestion` calcula `(current * 0.8).max(1000) = 1000`, y como `1000 < current` es falso, nunca baja.

- **Disparador:** bitrate de transmisión entre 500 y 999 kbps (el rango permitido es 500 a 25.000, `src/config.rs:1297`) con "Bajar la calidad si la conexión no alcanza" activado.
- **Impacto:** la opción está desactivada de hecho para esos bitrates, sin aviso.
- **Dirección:** garantizar `floor_kbps <= target_kbps`, sin mínimo absoluto cuando el objetivo es menor.

### F18 · Media-baja · Los errores de WASAPI se tragan después de la primera apertura y el canal queda mudo sin aviso

`src/win/audio.rs:45-67` y `src/win/audio.rs:164-183`

En `capture`, la rama `Err(_) if follows_default && opened` descarta **cualquier** error (no solo "no hay dispositivo por defecto"), espera un segundo y reintenta para siempre; `opened` nunca se reinicia. En `monitor` pasa lo mismo con `Err(_) if device_id.is_none() && opened`. El comentario de `src/win/audio.rs:42-44` promete que "un flujo que nunca abrió termina con error", pero eso solo vale antes de la primera apertura.

- **Disparador:** un micrófono o una salida por defecto que se abrió alguna vez y después falla por un motivo permanente (el nuevo dispositivo por defecto no acepta el formato, queda en uso exclusivo, etc.).
- **Impacto:** el canal o el monitor quedan mudos, sin `error()` visible ni entrada en el diagnóstico. El usuario no tiene forma de saber por qué no hay sonido.
- **Dirección:** reintentar solo el caso "no hay dispositivo por defecto", y guardar el último error tras varios fallos.

### F19 · Baja · El mixer entrega audio que se descarta si el encoder todavía no está en `Shared`

`src/audio.rs:459-464`, `src/app.rs:1495-1498`, `src/win/encoder.rs:415-416` y `src/win/capture.rs:265`

El hilo `video-encoder` marca `encoder_ready` apenas arranca (`src/win/encoder.rs:416`), antes de que `Encoder::new` devuelva y `encoder_for` guarde el `Encoder` en `Shared` (`src/win/capture.rs:265`). El sink del mixer solo llama a `push_audio` si `shared.encoder` es `Some`.

- **Disparador:** la ventana entre el arranque del hilo y el guardado del encoder, que dura unos milisegundos en cada sesión; o que `Encoder::new` falle después de lanzar el hilo de video (por ejemplo, si no se puede crear el hilo `audio-encoder`, `src/win/encoder.rs:240-243`), porque entonces `encoder_ready` queda en `true` con `shared.encoder == None`.
- **Impacto:** en el primer caso se pierde el primer bloque de audio; en el segundo, todo el audio de la sesión queda silencioso mientras la sesión parece viva.
- **Detalle menor:** `push_audio` usa un `mpsc::channel()` sin cota (`src/win/encoder.rs:236`, `:265-269`), así que si el codificador AAC se traba, la cola crece sin límite.
> **Verificación (Confirmado con matiz):** `Mixer::start` duerme 10 ms (`src/audio.rs:469`) antes del primer bloque, lo que achica la ventana de carrera. Además, si `Encoder::new` falla, `encoder_for` devuelve `Err` y aborta `Session::start` o el hilo de captura (`src/win/capture.rs:650`), por lo que no queda una sesión viva y muda. La carrera inicial y el canal sin cota sí son reales.

### F20 · Baja · El monitor en un dispositivo elegido no se recupera al reconectarlo

`src/win/audio.rs:164-183` y `src/audio.rs:738-755`

Con `monitor_device` elegido, si el dispositivo se desenchufa, `render` devuelve error, el hilo termina y guarda el error. `refresh_monitor` compara solo dispositivo e inputs, ve el mismo estado y no recrea el monitor. Además, `Monitor::start` descarta con `.ok()` un fallo al crear el hilo, así que `error()` queda en `None`.

- **Impacto:** al volver a enchufar el dispositivo, el monitoreo sigue muerto y con el error viejo en pantalla hasta cambiar de dispositivo o reiniciar la app. Con el dispositivo por defecto sí se recupera.

### F21 · Baja · `silent()` deja el estado de la puerta de ruido congelado

`src/audio.rs:317-323`

Cuando no hay paquetes durante 50 ms o más, `capture` llama a `shared.silent()`, que solo pone los picos en cero: no alimenta muestras cero al `ChannelDsp` ni reinicia `gate_open` y `gain_reduction`.

- **Impacto:** la puerta de ruido queda en su último estado (abierta o en retención) y al volver un sonido débil deja pasar ruido durante el hold y el release; la interfaz sigue mostrando "Ahora está abierta" o "Ahora baja X dB" con valores viejos.

### F22 · Media · Cambiar de fuente en vivo deja la sesión sin captura y sin final

`src/win/capture.rs:864-881` (con `src/app/scene_ui.rs:305-324`)

`switch_source` detiene la captura vieja y vacía el lienzo (líneas 865-871) **antes** de intentar la nueva: si `start_capture` devuelve `Err`, el `?` de la línea 876 sale con `self.control` en `None`.

- **Disparador:** cambiar de escena o de fuente con una grabación o transmisión en curso, y que la captura nueva no arranque (monitor desconectado, WGC que no inicia, ventana que no se puede capturar). En `start_capture` (`:972-997`) un monitor pasa por duplicación y, si falla, por WGC: los dos pueden fallar.
- **Impacto:** `Session::is_finished()` (`:912-914`) devuelve `false` para siempre cuando `control` es `None`, así que `src/app.rs:1860` nunca corta la sesión: la grabación y la transmisión siguen con el cuadro vacío (la escena ya se cambió y `set_composition` se aplicó igual). El único rastro es un mensaje en la barra de estado.
- **Detalle:** con una ventana ya cerrada, `WindowCapture::start` devuelve `Ok` con `thread: None` (`:348-356`), así que `is_finished()` da `true` y `src/app.rs:1860-1861` termina la sesión entera con `StopReason::Ended`, aunque el usuario solo cambió de fuente.
- **Dirección:** arrancar la captura nueva antes de soltar la vieja, o guardar la vieja y restaurarla si `start_capture` falla; y que `switch_source` reporte el caso de la ventana cerrada en vez de darlo por bueno.

### F23 · Media · Una cámara colgada queda con el dispositivo tomado cuando no la descarta `reopen`

`src/camera.rs:339-354` (con `src/win/camera.rs:111-114` y `:144`)

El hook `close` que apaga la fuente de Media Foundation (`source.Shutdown()`) solo lo invoca `Camera::reopen` (`src/camera.rs:271-274`). `Drop` pone `stop`, limpia el `sink` y espera `CLOSE_WAIT` (2 s), pero no llama al hook: si el hilo está bloqueado en `reader.ReadSample`, que no tiene timeout, el `recv_timeout` vence, no hay `join` y el hilo sigue vivo con la cámara abierta.

- **Disparador:** una cámara que deja de mandar cuadros sin error, y después cualquier descarte que no sea `reopen`: quitarla o cambiar de dispositivo (`restart_camera`, `src/app.rs:844-853`), darla por perdida (`give_up`, `src/camera.rs:287-290`) o cerrar la app.
- **Impacto:** el hilo queda bloqueado con el dispositivo tomado y la luz prendida hasta que termina el proceso; abrir de nuevo esa misma cámara en la misma sesión puede fallar.
- **Dirección:** invocar el `close` guardado en `Drop` y en `give_up` antes de esperar, como hace `reopen`.
> **Verificación (Confirmado con matiz — cuidado con la dirección):** no llamar a `close()` de forma síncrona dentro de `Drop` en el hilo de UI, porque un driver colgado también puede trabarse en `source.Shutdown()` y congelar la ventana (el mismo motivo por el que `reopen` lo corre en otro hilo). Conviene lanzarlo en un hilo de limpieza.

### F24 · Media · Una cámara que entrega un cuadro y se cuelga se reabre en bucle, sin llegar nunca a `TRIES`

`src/app.rs:862-882` (con `src/camera.rs:249-258` y `:267-284`)

`watch_camera` reinicia `tries` a 0 en cuanto `shared.last` tiene **un** cuadro (líneas 864-867), y `reopen` arranca con `tries + 1`. `stuck()` vuelve a dar `true` a los `SILENCE` (3 s) sin cuadros.

- **Disparador:** un driver que al abrir entrega un cuadro y después se cuelga.
- **Impacto:** cada reapertura produce un cuadro, `tries` vuelve a 0 y a los 3 s se reabre de nuevo, para siempre. Nunca llega a `give_up()` ni se muestra "la cámara dejó de enviar imágenes": el dispositivo se abre y se cierra cada ~3 s y el diagnóstico repite "La cámara volvió a mandar imágenes".
- **Dirección:** reiniciar `tries` solo tras un rato de cuadros continuos (varios segundos o N cuadros seguidos), no con el primero.

### F25 · Baja · El puente entre tarjetas asume BGRA y copia en silencio si el escritorio viene en RGBA

`src/win/compositor.rs:757-780` (con `src/win/duplication.rs:325-345` y `:351-359`)

En el camino `across_cards` (otra placa) el staging se crea siempre en `DXGI_FORMAT_B8G8R8A8_UNORM` (línea 764), y `upload_capture` (`:372-378`) también lo da por BGRA. El camino de textura compartida, en cambio, usa `desc.Format` de la textura de origen (línea 740).

- **Disparador:** una máquina con dos placas (captura en una, lienzo en la otra) y una duplicación de escritorio que entregue `R8G8B8A8_UNORM`: `plain()` (`src/win/duplication.rs:351-359`) solo convierte las variantes sRGB, así que ese formato pasa tal cual.
- **Impacto:** `CopyResource` (línea 773) no copia nada cuando los formatos no son del mismo grupo y devuelve `void`, así que no hay error: `Map` lee un staging sin inicializar y se sube basura o el cuadro viejo, sin aviso.
- **Dirección:** crear el staging con el formato de la textura de origen, o convertir al formato que espera `upload_capture`.

### F26 · Baja · Un error permanente al pasar el cuadro a la escena deja la captura viva y congelada

`src/win/capture.rs:640-652`

`Sink::frame` descarta el resultado de `stage.push_capture(...)` (línea 649) porque "la próxima imagen puede copiarse"; después llama a `encoder_for`, que solo falla si el encoder todavía no existe.

- **Disparador:** un fallo que no se recupera (dispositivo perdido, puente entre tarjetas que no copia, `AcquireSync` que siempre agota los 100 ms).
- **Impacto:** la captura sigue viva y el encoder sigue grabando el último cuadro del lienzo, congelado, sin aviso ni corte.
- **Dirección:** contar fallos consecutivos y terminar la captura (o avisar) como se hace con `unusable`.

### F27 · Baja · `snapshot` espera 50 ms la conversión y devuelve `Ok(())` igual

`src/win/encoder.rs:102-127`

El bucle espera hasta 50 × 1 ms a que `GetData` confirme la conversión a NV12 y, si nunca llega, sale con `Ok(())`. Su propio doc dice que espera hasta que la GPU terminó, porque entregarla antes mostraba cuadros a medio dibujar.

- **Disparador:** una conversión más lenta que ~50 ms (lienzo 4K, placa integrada ocupada).
- **Impacto:** el encoder recibe un cuadro a medio convertir en lugar de un error.
- **Dirección:** devolver `Err` al vencer el plazo, o seguir esperando con un plazo mayor.
> **Verificación (Confirmado con matiz — cuidado con la dirección):** devolver `Err` tras 50 ms haría que `produce_frames` (`src/win/encoder.rs:344-348`) llame a `record_error` y aborte toda la grabación/transmisión por un pico puntual de GPU. Conviene propagar de inmediato errores reales de `GetData` (p. ej. `DEVICE_REMOVED`) y, en timeout, esperar con un plazo mayor chequeando `stop` o saltear el cuadro.

### F28 · Baja · `Stage` descarta los errores de composición y `set_composition` puede dejar texturas huérfanas

`src/win/compositor.rs:870-888` y `:406-419`

`Stage::push_camera`, `set_composition` y `start_fade` hacen `let _ =` del `Result` y llaman igual a `changed()`, así que la versión sube y la vista previa se redibuja aunque la escena no se haya cambiado. En `Compositor::set_composition`, el `?` de la línea 411 corta con bitmaps ya insertados y sin el `retain` de la 415.

- **Disparador:** un fallo de `CreateTexture2D` o `UpdateSubresource` al cambiar de escena o al llegar un cuadro de cámara (dispositivo perdido, memoria agotada).
- **Impacto:** se sigue dibujando la escena anterior sin aviso, y las texturas nuevas quedan en el mapa sin usarse.
- **Dirección:** propagar o loguear el error, y en `set_composition` insertar los bitmaps solo cuando todos se crearon bien.

### F29 · Baja · El camino de falla al crear los hilos del encoder hace `join` sin plazo y puede colgar

`src/win/encoder.rs:208-226` (con `src/win/mf.rs:568-585`)

Si `thread::Builder::spawn` falla para el segundo o tercer hilo, el cierre de los ya arrancados pone `inner.stop` y hace `join` a secas (línea 221). El hilo `video-encoder` puede estar bloqueado en `GetEvent(MF_EVENT_FLAG_NONE)` (`src/win/mf.rs:576`), que no tiene timeout y al que `stop` no despierta.

- **Disparador:** un encoder de hardware colgado que todavía no emitió ningún evento, y un fallo al crear otro hilo.
- **Impacto:** `Encoder::new` no vuelve nunca. Se llama desde `encoder_for` (`src/win/capture.rs:236-269`), o sea desde el hilo de captura o desde el hilo de interfaz (`without_capture`, `:848-859`), así que puede congelar la ventana. `stop_threads` (`:282-296`) sí espera con `STOP_WAIT` por este mismo motivo.
- **Dirección:** usar la misma espera acotada de `stop_threads` en el camino de falla.

### F30 · Baja · Resultados de Win32 ignorados que dejan el estado mentiroso

`src/win/sys.rs:97-106` y `:208-224`

- `hide_new_windows` marca `HOOK_INSTALLED` con `replace(true)` **antes** de `SetWindowsHookExW` y descarta el resultado (`:102-104`): si el hook no se instala, no se reintenta nunca en ese hilo y los diálogos («Guardar como») salen en la grabación.
- `place_overlay` no mira el resultado de `SetWindowRgn` (`:221`): si falla, Windows no se queda con la región y el `HRGN` se filtra en cada cambio de forma.
- **Dirección:** marcar `HOOK_INSTALLED` solo si el hook se instaló, y chequear `SetWindowRgn` (con `DeleteObject` si falló).

### F31 · Baja · En `capture_window` hay salidas que se saltean el cierre de la cola de mensajes y resultados que se descartan

`src/win/capture.rs:396-420` y `:482-486`

- Las salidas con `?` de las líneas 396-404 (crear la cola, elegir el dispositivo, el cast a `ID3D11Multithread`) vuelven sin `shut_down(&controller)`, que solo se llama en el camino feliz (`:485`).
- `SetTimer` (`:420`) y `SetMultithreadProtected` (`:404`; también en `:854`) se descartan con `let _`. Si `SetTimer` devuelve 0, `pump` (`:535-553`) nunca recibe `WM_TIMER` y no detecta que la ventana pasó a pantalla completa: se queda en WGC con la imagen congelada de un juego en fullscreen exclusivo, que es justo lo que el comentario de la cabecera dice evitar.
- **Dirección:** un guard que llame a `shut_down` en todas las salidas, y fallar o avisar cuando `SetTimer` o `SetMultithreadProtected` no funcionan.
> **Verificación (Confirmado con matiz — trampa crítica en la dirección):** `ID3D11Multithread::SetMultithreadProtected(true)` devuelve el estado **anterior** (`false` en todo contexto nuevo), **no** un error; fallar o avisar cuando devuelve `false` rompería todas las sesiones. Sí son válidos el guard para `shut_down(&controller)` en los `?` de `:401`/`:404` y verificar `SetTimer == 0`.

### F32 · Baja · Un aviso de estado repetido no se vuelve a mostrar

`src/app/main_ui.rs:439-450`

`help_line` guarda en la memoria de egui un solo par `(texto, instante)` bajo un id fijo. Si el texto del aviso es igual al guardado, toma el instante viejo; como `now - since` ya supera `NOTICE_FOR` (12 s), el aviso se filtra a `None` y en su lugar se muestra la ayuda de la fuente.

- **Disparador:** dos acciones con el mismo texto separadas por más de 12 s sin otro aviso en el medio (por ejemplo "Buscar versiones nuevas" dos veces, o "Copiar informe de diagnóstico" dos veces).
- **Impacto:** el segundo aviso no aparece nunca.
- **Dirección:** identificar cada `set_status` con un número de secuencia y comparar por instancia, no por texto.

### F33 · Baja · El aviso de ocultamiento de la ventana miente en reposo y queda pegado tras un fallo

`src/app/main_ui.rs:220-229` y `:511-519`; `src/app.rs:2136-2159`

- **En reposo:** el encabezado dice "Solo la ves vos" cuando `capture_hidden_ok` es `true`, pero en reposo la ventana **no** está excluida de las capturas: `apply_capture_visibility` solo la excluye con sesión activa (`src/app.rs:2137-2144`).
- **Tras un fallo:** `capture_hidden_ok` solo se asigna cuando `exclude` es `true` (`:2145-2146`); al terminar la sesión nadie lo vuelve a `true`, así que el texto rojo del encabezado y el aviso "Windows no pudo ocultar Mirilla: el público puede ver la ventanita" quedan pegados en Preparar hasta la próxima sesión.
- **Dirección:** condicionar el encabezado a la sesión (o poner otro texto en reposo) y resetear `capture_hidden_ok` al terminar la sesión.
> **Verificación (Confirmado con matiz — cuidado con la dirección):** `warnings()` (`src/app/main_ui.rs:497-519`) solo se muestra en reposo (`!moment.on`); resetear `capture_hidden_ok = true` al terminar la sesión volvería inalcanzable el aviso de `:511-519` y lo borraría del Diagnóstico (`src/app.rs:2266`). Conviene cambiar el texto en reposo y/o permitir descartar el aviso en vez de resetearlo ciegamente al terminar.

### F34 · Baja · Las manijas de los costados no redimensionan las capas de Texto, y las de Alertas mueven la capa

`src/app/scene_ui.rs:1284-1301` y `:1324-1336`

Las ocho manijas se dibujan y se detectan para cualquier capa seleccionada que no esté bloqueada, y el cursor cambia a redimensionar. Después, `drag_item` no las usa: en `LayerKind::Alerts` ignora `resize` y solo aplica `moved` (`:1333-1336`), y en `LayerKind::Text` el tamaño sale de `to.h / from.h` (`:1328`), que con la manija derecha `(1, 0)` no cambia (no es esquina, así que `resized_rect` no escala) y con la izquierda `(-1, 0)` solo mueve el ancla en X.

- **Disparador:** seleccionar una capa de Texto o de Alertas y arrastrar una manija lateral (o cualquier manija, en Alertas).
- **Impacto:** en Texto la manija derecha no hace nada y la izquierda corre el texto sin agrandarlo; en Alertas la manija mueve la capa.
- **Dirección:** no dibujar manijas en las capas que no redimensionan, o derivar el tamaño de la escala horizontal también.

### F35 · Media · El bitrate propio de grabación no se guarda: `apply_settings` no lo copia

`src/app.rs:1974-2062` (con `src/app/output_ui.rs:214-228`, `src/config.rs:929-931` y `src/app.rs:208-212`)

`apply_settings` copia el borrador de Ajustes campo por campo, y `recording_bitrate_kbps` no está en la lista. Es el único campo editable de las páginas de Ajustes que no se copia: de los 36 campos de `Config` que tocan `settings_ui.rs` y `output_ui.rs`, los demás están todos en el bloque de copias (`output_dir` por `typed_output_dir`, `canvas` y `vertical_layout` condicionalmente, y `scenes` y `active_scene` solo se leen).

- **Disparador:** en reposo, Ajustes › Grabación › Avanzado, tildar "Propio" y poner un bitrate; cerrar con OK.
- **Impacto:** el valor se descarta: al reabrir Ajustes vuelve a "calidad" y las grabaciones usan el bitrate de la calidad (`recording_bitrate`, `src/app.rs:210-211`).
- **Dirección:** agregar `c.recording_bitrate_kbps = new.recording_bitrate_kbps;` y un test como los que ya hay de `apply_settings`.

### F36 · Media-baja · El bitrate adaptativo no arranca si la transmisión se suma a una sesión en curso

`src/app.rs:2693-2715` (con `:1255-1262`, `:1416-1421` y `:2170-2175`)

`self.adaptive` se crea solo en la transición `Prepare → Bar` de `apply_overlay_mode`, y solo si en ese momento ya se está transmitiendo (`:2707-2710`). Si la sesión ya está activa (grabación o repetición), `start_streaming` reutiliza la sesión (`start_session` devuelve `true` en `:1417-1418`), el modo no cambia y `apply_overlay_mode` retorna temprano (`:2685-2686`): `adaptive` queda en `None` y `tick_adaptive_bitrate` sale por `let Some(ab) = … else { return }` (`:2175`).

- **Disparador:** grabar (o tener la repetición instantánea) con "Bajar la calidad si la conexión no alcanza" activado, y empezar a transmitir.
- **Impacto:** el bitrate nunca baja aunque haya cuadros perdidos, sin aviso. Además, si la transmisión se corta y vuelve en la misma sesión, `finish_stop_streaming` (`:1329-1348`) no reinicia `adaptive` ni `last_stream_drops`, así que la segunda arranca desde el estado de la primera.
- **Dirección:** crear o reiniciar `adaptive` en `start_streaming` cuando no exista o la transmisión anterior se haya cortado, y registrar el objetivo en el diagnóstico.

### F37 · Media-baja · Editar atajos durante una sesión no tiene efecto

`src/app.rs:2119-2131` y `:3422-3425` (con `src/app/settings_ui.rs:68-71` y `:212-218`)

`hotkeys_wanted` mantiene los atajos registrados con Ajustes abierto si hay sesión (`!settings_open || session_active`), para que Stop y Pausa sigan funcionando desde un juego. Pero `locked_during_session` solo bloquea Transmisión, Grabación y Video: Atajos, General y Audio se pueden editar en sesión. Al cerrar, `close_settings` aplica el borrador y llama a `sync_hotkeys`, que ve `wanted == hotkeys_bound == true` y no vuelve a registrar nada.

- **Disparador:** con una grabación o transmisión en curso, abrir Ajustes › Atajos, cambiar una combinación y cerrar.
- **Impacto:** la combinación nueva no queda registrada hasta abrir y cerrar Ajustes en reposo o reiniciar; mientras tanto, la vieja sigue disparando su acción. El comentario de `:2119-2121` dice que una sesión "locks every setting", lo que no es cierto para General, Audio ni Atajos.
- **Detalle:** `bind_hotkeys` marca `hotkeys_bound = true` antes de comprobar que haya atajos (`:2084-2086`), así que si `GlobalHotkeys::new` falló el flag miente.
- **Dirección:** bloquear Atajos durante la sesión (como Video), o volver a registrar en `close_settings` cuando `hotkeys` cambió.

### F38 · Media-baja · En modo tirita, la pregunta de terminar la transmisión no aparece si la ventana está oculta

`src/app.rs:1092-1109`

En `OverlayMode::Bar`, `ask()` con `Confirm::StopStream` prende `controls_open` y `asking_to_end` en la ventanita y retorna (`:1096-1099`), antes del `show_window` de `:1106-1108` que usa el camino general.

- **Disparador:** tirita oculta o minimizada (por ejemplo con "Minimizar a la bandeja") y "Confirmar antes de detener la transmisión" activado; el usuario aprieta el atajo o el menú de la bandeja para detener.
- **Impacto:** la pregunta se dibuja en una ventana que no se ve y la transmisión sigue: el atajo parece no hacer nada.
- **Dirección:** llamar a `show_window(ctx)` también en esa rama cuando la ventana está oculta o minimizada.

### F39 · Baja · Si el hilo finalizador o el de descarga mueren, la app queda esperando para siempre

`src/app.rs:1805-1807` y `:1740-1742`

`RecState::Saving(rx)` y `Updating::Downloading(rx)` solo reaccionan a `Ok(result)` de `try_recv()`; si el hilo emisor termina sin enviar (un pánico en `file.finish()` o en `update::download`), el canal queda desconectado y el estado no cambia nunca.

- **Impacto:** en `Saving`, `start_session` devuelve `false` (`:1419`) y no se puede grabar, transmitir ni usar la repetición hasta reiniciar; en `Downloading`, el modal queda en "Descargando…" y no se puede cerrar con Escape ni con un clic afuera (`:3017-3020`).
- **Detalle:** el chequeo de actualizaciones sí lo contempla (`:1705-1710`).
- **Dirección:** tratar `Err(TryRecvError::Disconnected)` como error en los dos casos.
> **Verificación (Exagerado):** ninguno de los dos hilos tiene un `return` previo a `tx.send(...)`, así que solo se desconectan ante un pánico — y en release `Cargo.toml:45` define `panic = "abort"`, que cierra el proceso en vez de colgar la UI. Aun así, manejar `Disconnected` es buena higiene para debug/tests.

### F40 · Baja · La pregunta de terminar la transmisión queda colgada si la transmisión se corta con la grabación en curso

`src/app.rs:1329-1348` (con `src/app/overlay_ui.rs:184-197`, `:505-509` y `:586-604`)

`asking_to_end` solo se limpia en `close_all()` (que se llama al empezar o terminar una sesión), al togglear los controles o al tocar el propio cartel. `finish_stop_streaming` no la toca: si la transmisión se corta sola y la grabación sigue (`keep_recording_when_stream_stops`, o una grabación iniciada a mano), el modo sigue en tirita y el cartel "¿Terminar la transmisión?" se sigue dibujando aunque no haya transmisión.

- **Impacto:** si el usuario pulsa "Terminar", `OverlayAction::Stop` cae en `end_session` (`src/app.rs:2615-2617`) y detiene la grabación sin preguntar.
- **Dirección:** limpiar `asking_to_end` en `finish_stop_streaming` y cuando deja de haber transmisión.

### F41 · Baja · "Se cortó la conexión: reconectando…" cuando no se reconecta

`src/app.rs:2524-2531` (con `src/app/stream_ui.rs:211-224`)

`session_troubles` marca `cut` tanto con `Reconnecting(_)` como con `Failed(_)` y muestra "Se cortó la conexión: reconectando…". En `stream_upkeep`, cuando el destino principal falla y quedan otros sanos, se quita el sink principal, se guarda `primary_error` y el cliente queda en `Failed` sin reintento automático: el reintento es manual desde Estadísticas.

- **Impacto:** la tirita anuncia una reconexión que no ocurre.
- **Dirección:** distinguir `Reconnecting` de `Failed` en el aviso.

### F42 · Baja · Los canales de los workers de Twitch no detectan el cierre sin evento

`src/app.rs:2363-2435` (con `:2467-2477` y `:3073-3077`)

`poll_twitch` consume con `try_iter()` y nunca mira si el emisor se desconectó. `twitch_category` solo se vacía cuando llega una respuesta (`:2432-2434`), y el worker de chat solo arranca si `twitch_worker.is_none() && twitch_category.is_none()` (`:3075`).

- **Disparador:** un worker que muere sin emitir (un pánico en el hilo de red).
- **Impacto:** `ask_category` devuelve `false` para siempre (`:2470-2472`) y el chat y las alertas no vuelven a arrancar mientras se transmita a Twitch, hasta reiniciar.
- **Dirección:** revisar `Disconnected` por canal, como se hace con el chequeo de actualizaciones.
> **Verificación (Exagerado):** todos los hilos de `TwitchWorker` emiten un evento terminal en cada salida normal (salvo cuando ya fueron soltados con `stopped()`), y en release `panic = "abort"` termina el proceso. Tratar `Disconnected` sirve solo como defensa en debug/tests.

### F43 · Baja · `recover_last_recording` borra el pendiente antes de reparar y se traga los demás errores

`src/app.rs:597-612`

`last_recording.take()` y el `save()` ocurren antes de `mp4::repair`. Solo se restaura el pendiente con `Err(WouldBlock)` (otra instancia todavía escribiendo); cualquier otro error cae en `_ => {}`.

- **Disparador:** un permiso, un archivo borrado o un error de E/S al reparar.
- **Impacto:** la grabación interrumpida queda sin convertir y sin ningún aviso, y no se reintenta en el próximo arranque. (El aviso falso de recuperación es F14.)
- **Dirección:** guardar el pendiente de nuevo ante un error que no sea definitivo, o avisar.
> **Verificación (Confirmado con matiz):** limpiar y guardar `last_recording` antes de `repair` es protección intencional contra bucles de crash (`src/app.rs:600`). Al restaurar/avisar tras un `Err`, tratar `ErrorKind::NotFound` (archivo borrado por el usuario) como definitivo para no avisar ni reintentar siempre.

### F44 · Baja · El error de captura al detener se pisa con el mensaje de éxito

`src/app.rs:1553-1579` (con `:1805-1818`)

`stop_message` arma el aviso "La captura se detuvo: …; guardando…" con el error de `session.stop()`, pero cuando el guardado termina, `poll` reemplaza el estado por "Grabación guardada en '…'" (`:1811-1818`). En la rama sin grabación, el `Result` de `encoder.finish()` se descarta dentro del hilo (`:1555-1559`).

- **Impacto:** el usuario no llega a ver por qué se detuvo la captura si el archivo se guardó.
- **Dirección:** conservar el error en el mensaje final, o registrarlo en el diagnóstico.

### F45 · Baja · Un fallo de actualización por sesión activa deja el instalador sin usar

`src/app.rs:1740-1747` y `:2973-2989`

Si la descarga termina con una sesión iniciada (hotkey o bandeja durante la descarga), el estado pasa a `Updating::Failed("Terminá la grabación…")` y el MSI no se registra para instalar. El diálogo filtra el instalador cuando el estado es `Failed` (`:2973`), así que desaparece el botón "Actualizar ahora" y solo queda "Web"; `Failed` se limpia cuando llega otro resultado del chequeo de actualizaciones (`:1731-1733`) o al reiniciar.

- **Impacto:** el usuario termina la grabación y se queda sin poder instalar lo que ya bajó.
- **Dirección:** no filtrar el instalador por un error transitorio, o limpiar `updating` al cerrar el diálogo.
> **Verificación (Confirmado con matiz):** ocultar el botón del instalador ante un error real de descarga es intencional y está probado (`src/app.rs:2931, 4289`), así que no conviene sacar el filtro de `Failed`; usar un estado distinto para "descargado con sesión activa" o limpiar al cerrar el diálogo.

### F46 · Baja · El diálogo de conflicto de streaming no explica el conflicto real y tiene una rama inalcanzable

`src/app.rs:220-228`, `:2874-2890` y `:3360-3374`

`StreamConflict` guarda `cbr` y `keyframe_secs`, pero `confirm_dialog` solo mira `codec` y `video_kbps`. Si el conflicto es solo por control de tasa (grabación VBR, transmisión CBR) y los bitrates coinciden, el aviso dice "Se está grabando a 4500 kbps, y la transmisión va a 4500: el video se empieza de nuevo…" sin decir por qué.

- **Detalle:** `keyframes_too_far` (`profile.keyframe_secs > 4`, `:3372`) no se alcanza con configuración real: una grabación usa 2 s (`:1464`) y el intervalo de la transmisión se recorta a 1..=4 (`src/config.rs:1305`). Solo lo llega el test de `:4750`, que arma un `EncodingProfile` con 8.
- **Dirección:** usar `cbr` y `keyframe_secs` para el motivo, o sacar el campo y la condición.

### F47 · Media · Un campo anidado malformado tira el objeto entero, y con él la clave de transmisión o los tokens

`src/config.rs:1338-1350` (con `:1168-1174`)

`Config::parse` valida cada campo de primer nivel por separado, pero cada objeto anidado (`stream`, `twitch`, `hotkeys`, `scenes`) se deserializa entero: si un solo campo interno no se entiende, el objeto completo se descarta y queda el de por defecto.

- **Disparador:** un `settings.json` con un valor inválido dentro de `stream` (por ejemplo `"service": "twitchh"` o un número donde va texto), o dentro de `twitch`, `hotkeys` o `scenes`: una edición a mano o un archivo escrito por una versión más nueva.
- **Impacto:** con `stream` caído se pierde la `key` cifrada (y las de `profiles` y `extra_targets`) sin que `secrets_lost` lo marque, porque `unseal_secrets` no llega a ver nada, y el siguiente `save` la pisa en disco. Con `twitch` se pierden los tokens, con `hotkeys` todos los atajos y con `scenes` todas las escenas. El comentario de `:1338-1341` promete que "a setting that cannot be read … only loses itself".
- **Dirección:** aplicar el patrón de `second_or_none` (`:780-783`) un nivel más abajo: deserializar `stream`, `twitch`, `hotkeys` y `scenes` campo por campo.

### F48 · Media · `AltRight` como push-to-talk se dispara con AltGr

`src/win/hotkeys.rs:118-155` (con `:404-411`)

La detección de AltGr solo se activa cuando el Ctrl izquierdo está entre las teclas vigiladas (`:139-147`): si no lo está, el Alt derecho de AltGr pasa por `change()` (`:153`) y cuenta como pulsación del atajo. Y aun con el Ctrl vigilado, cuando la secuencia se reconoce como AltGr (`:124-129`) el Alt derecho sigue entrando a `change()`.

- **Disparador:** push-to-talk (o el segundo) asignado a `AltRight` en un teclado con AltGr (es-AR, LatAm, ES), donde AltGr llega como Ctrl izquierdo + Alt derecho.
- **Impacto:** cada AltGr (para `@`, `\`, `{`, `]`) abre el micrófono y lo deja abierto hasta soltar la tecla: audio no buscado en plena transmisión.
- **Dirección:** detectar Ctrl izquierdo → Alt derecho (E0) siempre, esté o no vigilado, y suprimir el Alt derecho en `change()` mientras `altgr_ctrl` esté activo.
> **Verificación (Descartado — falso positivo):** en teclados con AltGr (`es-AR`, LatAm, `ES`), **AltGr es la tecla física Alt derecho** (Windows envía `CtrlLeft` sintético + `AltRight`). `LoneKeys` suprime a propósito el `CtrlLeft` sintético para que AltGr no dispare un push-to-talk asignado a `ControlLeft`. Aplicar la dirección propuesta rompería `AltRight` como push-to-talk en todos los teclados con AltGr.

### F49 · Media-baja · `landscape_canvas` confunde "Estirar a 16:9" con el ajuste manual "Estirar"

`src/scene.rs:980-990` (con `:696-703`)

`landscape_canvas` deduce el estirado de `Frame::Box { fit: Fit::Stretch }`, pero `composition()` arma ese `fit` con `if c.stretch_16_9 { Fit::Stretch } else { c.fit }` (`:701`): el `Fit::Stretch` manual que ofrece el combo "Ajuste" de Propiedades (`src/app/scene_ui.rs:1108`) es indistinguible del que pone "Estirar a 16:9".

- **Disparador:** una captura que no es 16:9 (1024×768, por ejemplo) con "Ajuste = Estirar" elegido a mano y "Estirar a 16:9" desmarcado.
- **Impacto:** el lienzo se calcula 16:9 (1366×768) en vez del tamaño de la fuente, y la captura sale estirada en la grabación sin que nadie haya pedido 16:9.
- **Dirección:** usar `CaptureItem.stretch_16_9` (o llevar ese flag a `DrawLayer`) en vez de derivarlo del `Frame`.

### F50 · Media-baja · Un error de lectura de `settings.json` se trata como archivo ausente y el siguiente guardado lo pisa

`src/config.rs:1177-1190` y `:1358-1374`

`load_from` convierte cualquier fallo de `fs::read` en `None` y devuelve `Self::default()`, igual que si el archivo no existiera. Y `save_to` usa `load_from` para reconciliar `last_recording` (`:1362`): con una lectura fallida, `on_disk` queda en `None` y, si esta instancia no cambió `last_recording`, lo limpia en memoria y escribe `null`.

- **Disparador:** el archivo existe pero no se puede leer en ese momento (un lock, el antivirus, permisos), o la lectura coincide con el renombrado atómico de otra instancia.
- **Impacto:** al arrancar, la app corre con defaults y el primer `save` (al cambiar un ajuste, al salir) reemplaza el archivo real; en una grabación en curso, el `last_recording` que iba a repararse se pierde.
- **Dirección:** distinguir `ErrorKind::NotFound` de los demás errores: ante un fallo de lectura, no reconciliar ni escribir.

### F51 · Baja · La bandeja dice "En directo" con la transmisión fallida o detenida

`src/tray.rs:55-80` (con `src/app.rs:1789-1800`)

`TrayState.streaming` se arma con `stream_state.is_some()` (`src/app.rs:1797`), y `icon()` y `tooltip()` solo miran `streaming` y `stream_connecting`. Con el cliente en `Failed` (clave rechazada, por ejemplo) o en `Stopped`, el icono es el de vivo y el tooltip dice "Mirilla · En directo", mientras la pantalla de transmisión muestra "Error de transmisión" o "Detenido" (`src/app/stream_ui.rs:82-86`).

- **Impacto:** la bandeja informa que hay transmisión justo cuando se cayó.
- **Dirección:** llevar el estado real (`live` / `failed`) a `TrayState` y usarlo para el icono y el tooltip.
> **Verificación (Exagerado):** `Stopped` es inalcanzable mientras `stream: Some(...)` existe; en transmisión simple con `Failed`, `stream_upkeep` limpia `stream` en el mismo `poll()` (como mucho parpadea 1 tick porque `tray.update` corre antes en `:1802`). El único `Failed` persistente es en multitransmisión cuando falla el destino principal pero otro destino sigue en vivo, caso en el que la transmisión **sí** sigue activa (calcular `TrayState` solo desde el principal ocultaría erróneamente el indicador).

### F52 · Baja · El parseo de atajos acepta una tecla sola y la registra en todo Windows

`src/win/hotkeys.rs:329-343` (con `src/hotkeys.rs:23-46`)

`parse` acepta cualquier `Key::from_name` con o sin modificadores: `HotKey::new((!mods.is_empty()).then_some(mods), code(key)?)` registra la tecla sola. La regla de que sin Ctrl ni Alt solo pueden ser F-keys vive en `format` (`src/hotkeys.rs:23-37`), o sea al escribir desde Ajustes, no al leer.

- **Disparador:** un `settings.json` con `"record": "R"` o `"shift+R"` escrito a mano.
- **Impacto:** la letra queda capturada globalmente en todo Windows, que es justo lo que el comentario de `src/hotkeys.rs:24-25` quiere evitar.
- **Dirección:** validar en `parse` o en `bind`.

### F53 · Baja · Teclas que egui informa y no se pueden registrar como atajo global

`src/win/hotkeys.rs:345-368`

`code()` tiene ocho renombres y después hace `name.parse::<Code>()` contra keyboard-types. egui 0.38 nombra distinto a varias teclas: `NumpadAdd` y `NumpadSubtract` se convierten en `Plus` y `Minus`, `ContextMenu` en `Menu`, y existen `Colon`, `Pipe`, `Questionmark`, `Exclamationmark`, `OpenCurlyBracket`, `CloseCurlyBracket` y `SuperLeft`, que no tienen `Code` equivalente.

- **Impacto:** `Ctrl+Numpad+`, `Ctrl+Menu`, `Ctrl+:` o `Ctrl+Super` no se pueden registrar y Ajustes los reporta como "no disponibles (¿los usa otra aplicación?)"; `Ctrl+Numpad-` se registra como el menos normal, que no es la tecla que se apretó.
- **Dirección:** agregar los renombres que sí existen (`NumpadAdd`, `NumpadSubtract`, `ContextMenu`) y no colapsar `Minus` con el menos del numpad.
> **Verificación (Exagerado):** (1) `hotkeys::format` (`src/hotkeys.rs:28-33`) ya filtra `SuperLeft`/`SuperRight` y rechaza teclas con `!supports(key)`, así que Ajustes no muestra "no disponibles (¿los usa otra aplicación?)" sino que ignora la pulsación. (2) `egui::Key` (0.38.1) no tiene variantes `NumpadAdd`, `NumpadSubtract` ni `ContextMenu` (`egui-winit` ya colapsa numpad `-` a `Key::Minus`, `+` a `Key::Plus` y la tecla menú a `Key::Menu`), por lo que `code()` no puede separar `NumpadSubtract` de `Minus`. Lo único corregible en `code()` es mapear `Key::Menu => Some(Code::ContextMenu)`.

### F54 · Baja · Si el hilo de teclas solas termina, el push-to-talk queda mudo sin aviso

`src/win/hotkeys.rs:232-300` (con `:418-425` y `:428-436`)

El bucle de `LoneListener` termina si `GetMessageW` devuelve 0 o -1; el hilo se va y `GlobalHotkeys.lone` queda con un listener muerto. `bind` solo informa los fallos al arrancar (`:420-423`), y `take_error` siempre devuelve `None`.

- **Impacto:** el push-to-talk deja de funcionar sin cartel ni reintento, hasta el próximo `bind`.
- **Dirección:** que el hilo avise por un canal cuando termina, y que `GlobalHotkeys` lo reporte como atajo fallido.
> **Verificación (Confirmado con matiz):** el disparador es muy raro (`GetMessageW` con `hWnd = None` solo devuelve 0 ante `WM_QUIT`). Si se implementa, suprimir el aviso en el cierre normal de `Drop` y usar `take_unassigned` (`src/app.rs:1698-1704`) en lugar de `take_error`, para no reportar fallo de todos los atajos globales.

### F55 · Baja · `apply_vertical_layout` descarta el recorte de la captura

`src/scene.rs:651-667` (contra `:640-645`)

`apply_canvas` en horizontal preserva `crop: item.transform.crop` (`:641`), pero `apply_vertical_layout` arma el `Transform` del layout y solo conserva `opacity` (`:659`), con lo que el recorte vuelve al de por defecto.

- **Disparador:** una captura con recorte manual y pasar a lienzo vertical (o alternar Landscape/Portrait).
- **Impacto:** el recorte se pierde, y volver a horizontal no lo recupera.
- **Dirección:** preservar `crop` igual que en `apply_canvas`.

### F56 · Baja · `WebcamItem.place` y `fill` no pasan por los clamps al leer `settings.json`

`src/scene.rs:797-816` (con `src/camera.rs:44-48` y `:110-124`)

`scene::within_range` solo clampa `item.transform`: `WebcamItem.place` se deserializa crudo (no pasa por `Place::within`, que es privado y solo aplica `CameraConfig::from`) y `WebcamItem.fill` no pasa por `Transform::clamped()`. Con un `place.x` enorme, `overlay_rect` hace `margin + room(...)` en `u32` (`src/camera.rs:121`).

- **Impacto:** en release el `min` final acota el resultado, pero en debug la suma desborda y el dibujo del overlay entra en pánico. En la práctica `place` se corrige solo cuando la cámara está configurada (`sync_legacy_into_scene` copia `camera.place`, ya clampeado); `fill` queda sin clampar.
- **Dirección:** clampar `place` y `fill` en `within_range` y usar `saturating_add` en `overlay_rect`.

### F57 · Baja · `extra_targets`: un id que desborda y `ensure_destinations` por encima del tope

`src/config.rs:541-557`, `:639-646` y `:656-670`

`ensure` y `add_extra_target` calculan el id nuevo como `max().unwrap_or(0) + 1`; con un `id: u64::MAX` en el archivo, la suma desborda (pánico en debug, 0 en release, contra el "never 0" de `:401`). Y `ensure_destinations` llama a `ensure` sin mirar `MAX_EXTRA_TARGETS`: con cuatro extras puede insertar un quinto, que `within_range` trunca en silencio al guardar.

- **Dirección:** `checked_add` (o el menor id libre) y respetar el tope en `ensure_destinations`.
> **Verificación (Confirmado con matiz — cuidado con la dirección):** `StreamConfig::within_range` (`src/config.rs:662-667`) también hace `max + 1` sin chequeo, y el truncado ocurre al *cargar* (`load_from`), no al guardar. Ojo: si `ensure_destinations` simplemente deja de insertar cuando ya hay `MAX_EXTRA_TARGETS`, `target_mut` (`:560-568`) cae en la rama `None` y pisa el servidor y clave del destino **principal**. Hay que mantener el invariante (1 reservado + ≤3 segundas cuentas) en `within_range` o hacer seguro `target_mut`.

## Inconsistencias

### I1 · Baja · `stretch_applies` siempre devuelve `false` en Windows

`src/app.rs:2750-2759`

Arranca con `cfg!(not(windows))`, así que en Windows es `false` siempre. Su único llamador (`src/app.rs:2771`) nunca toma la rama `stretch`, y el comentario que lo explica ("except on Linux with a GPU") ya no aplica. El compilador no lo marca porque `cfg!` es una constante en tiempo de ejecución, no un `#[cfg]`.

### I2 · Baja · `Session::recorded_area` y el estado que mantiene ya no los lee nadie

`src/win/capture.rs:161`, `:267`, `:922-924`

`Session::recorded_area()` solo se llama desde `stretch_applies` (I1), que en Windows es `false` constante. El `Mutex` `Shared.recorded_area` se escribe al crear el encoder y queda sin lectores.

### I3 · Baja · `RecordConfig` lleva campos que Windows ignora

`src/capture.rs:99-107`, llenados en `src/app.rs:1457-1461` y `src/main.rs:132-135`

`stretch_16_9`, `region` y `overlay` están marcados `#[cfg_attr(windows, allow(dead_code))]`: en Windows el recorte y la cámara salen de `composition`, como dice el propio comentario. Se siguen llenando en cada sesión.

### I4 · Baja · Una capa de imagen no se relee si el archivo cambia

`src/overlay.rs:497-502`

La clave de caché de una imagen es solo la ruta (`image:{path}`). Los archivos de texto sí se vigilan cada 750 ms (`TextFile::poll`, `src/overlay.rs:207-233`); las imágenes, no. Si el usuario edita el PNG o JPEG en disco, la escena sigue mostrando la imagen vieja hasta que vuelva a elegir el archivo (`OverlayCache::forget`, `src/overlay.rs:563`).
> **Verificación (Confirmado con matiz):** es incluso más estricto: `OverlayCache::forget` solo se llama en `remove_item` (`src/app/scene_ui.rs:404`), no al reelegir el mismo archivo desde Propiedades (`:1132-1137`).

### I5 · Baja · El comentario de `read_available` contradice los timeouts que pone `connect`

`src/rtmp.rs:862-863` contra `src/rtmp.rs:813-815`

El comentario dice "No read timeouts: Winsock leaves a socket whose receive timed out in an undefined state", pero `connect` deja `set_read_timeout(Some(IO_TIMEOUT))` y `set_write_timeout` puestos durante toda la vida del socket y nunca los limpia. Hoy las lecturas en vivo son no bloqueantes y no lo disparan, pero el handshake sí depende de ese timeout.

### I6 · Baja · Los errores de protocolo se tragan

`src/rtmp.rs:653`, `:1374`, `:1386`, `:1397-1398` y `src/twitch.rs:947`

`classify_live_message` hace `amf0_decode_all(&msg.payload).ok()?`: si un `_error` u `onStatus` del servidor trae un marcador AMF0 que el decodificador no soporta, el mensaje se ignora entero y la sesión se entera cuando cae el socket. Los ACK, el eco de `Window Ack Size` y el pong se escriben con `let _ =`, así que un pong que no sale no deja rastro (Twitch cierra con 4002). `Reader::take` convierte cualquier error de `read_event` en `Ignored` sin registro.
> **Verificación (Confirmado con matiz):** el informe mezcla el `PingResponse` de RTMP (`src/rtmp.rs:1397-1398`) con el cierre 4002 de WebSocket de Twitch; el pong de Twitch está en `src/twitch.rs:907` (`let _ = ws.flush();`). Ambos descartan errores.

### I7 · Baja · El comentario del ducking dice "muted or not", pero un micrófono silenciado no dispara el ducking

`src/audio.rs:667-677`

El `trigger` se calcula con `dsp::peak(block)` **después** de multiplicar por la ganancia (`src/audio.rs:646-654`), así que con el micrófono silenciado o en espera de push-to-talk da cero y el `Ducker` no baja nada. El comentario de la línea 667 dice lo contrario.

### I8 · Baja · Lo que se escucha por el monitor no es lo que se graba

`src/audio.rs:293-301` contra `src/audio.rs:665-689`

El búfer del monitor se llena en `deliver`, después de los filtros pero antes del `DelayLine` y del `Ducker`, que solo se aplican en `mix_block`. Además `MonitorFeed::fill` suma los canales y hace `clamp(-1.0, 1.0)` (`src/audio.rs:724`), sin el limitador que sí usan las pistas.

- **Impacto:** con "Bajar cuando hablo" o con desfase configurados, el monitoreo no los refleja, y con dos canales fuertes la suma satura duro en lugar de limitar.

### I9 · Baja · `list_devices` y `default_output` bloquean el hilo de interfaz pese al comentario

`src/win/audio.rs:23-39` y `:151-157`

Las dos lanzan un hilo y hacen `.join()`, y se llaman de forma sincrónica al abrir Ajustes, al arrancar y al tocar el nombre del micrófono (`src/app.rs:690-694`, `:1963`, `src/app/audio_ui.rs:473`). La enumeración WASAPI puede tardar cientos de milisegundos con endpoints Bluetooth o desconectados. Además, cualquier error se colapsa a `Vec` vacío o `None`, y la interfaz muestra "sin dispositivos" sin explicación.
> **Verificación (Confirmado con matiz):** sí bloquea la UI y traga errores, pero el comentario (`src/win/audio.rs:38`) explica mantener la inicialización COM MTA fuera del hilo STA de UI, no que sea no bloqueante.

### I10 · Baja · La documentación de los módulos de audio quedó desactualizada

`src/audio.rs:5-6`, `src/dsp.rs:1-2` y `src/audio.rs:535-538`

Las listas de filtros de los dos módulos no mencionan el ecualizador, que sí existe y se procesa en `ChannelDsp::process`. Y el comentario que justifica el limitador ("Each input is at most full scale") ya no es cierto: la ganancia de canal llega a unas 4×, el ecualizador suma hasta +20 dB y el compresor hasta +24 dB de makeup.

### I11 · Baja · La página Transmisión ofrece codificadores del códec equivocado

`src/app/settings_ui.rs:516-518` y `src/app/output_ui.rs:94-113` (con `src/app.rs:1466-1472`)

`connection_rows` usa el mismo `encoder_row` de Grabación, que lista `catalog.encoders(c.video_codec, …)` — el códec de **grabación** — y guarda en `c.video_encoder`. Pero toda sesión de streaming fuerza `VideoCodec::H264` (`src/app.rs:1469`), el único que lleva FLV.

- **Disparador:** elegir HEVC o AV1 en Grabación › Avanzado y abrir Transmisión › Video y conexión.
- **Impacto:** el combo ofrece codificadores HEVC o AV1 que la transmisión no va a usar; si se elige uno, `candidates` (`src/win/mf.rs:409-419`) lo busca entre los de H.264, no lo encuentra y cae a otro sin decirlo.
- **Dirección:** listar los codificadores de H.264 en la página de Transmisión, o separar la preferencia de codificador por destino.

### I12 · Baja · "Capturar el cursor" se bloquea en el menú y se deja cambiar en Propiedades durante una sesión

`src/app/scene_ui.rs:746-750` contra `:1111` y `:1184-1193`

El menú contextual envuelve "Capturar el cursor" (y "Estirar a 16:9" y la región) en `!self.is_session_active()`. En Propiedades, el checkbox de `c.cursor` queda fuera del guard de `:1116` y, cuando cambia, llama a `apply_source_change(ctx, true, None)` (`:1191-1192`), o sea `switch_source` en vivo.

- **Impacto:** dos caminos para el mismo ajuste con disponibilidad distinta.
- **Dirección:** unificar: si el cambio en vivo se soporta, sacar el guard del menú; si no, deshabilitar el checkbox durante la sesión.

### I13 · Baja · Quedan textos visibles fuera de `tr!`

`src/app/stream_ui.rs:82` y `:229`; `src/app/overlay_ui.rs:450` y `:549`

- `src/app/stream_ui.rs:229`: `set_status(format!("Stream error: {err}"))` es el único aviso de estado del proyecto que no pasa por `tr!`, y encima en inglés; las otras dos ramas del mismo archivo sí traducen (`:85`, `:221`).
- `src/app/stream_ui.rs:82`: el estado en vivo se muestra como `"LIVE"`, mientras `src/app/main_ui.rs:126` usa `tr!("En vivo", "Live")`.
- `src/app/overlay_ui.rs:549` y `:450`: los nombres accesibles del botón de micrófono y del de chat son `"Mic"` y `"Chat"` fijos.
- **Dirección:** pasar los cuatro por `tr!`.
> **Verificación (Confirmado con matiz):** `"Mic"` en `overlay_ui.rs:549` también se dibuja como texto visible del botón (`:565`), no solo nombre accesible; `"Chat"` y `"Mic"` pueden ser abreviaturas intencionales, mientras `"Stream error: ..."` y `"LIVE"` sí son omisiones claras.

### I14 · Baja · El mismo canal se llama "Juego" y "Audio de la PC" en la misma ventana

`src/app/audio_ui.rs:164-170` contra `:555-568` (y `src/app/settings_ui.rs:439`)

`channel_label(ChannelId::Desktop)` devuelve "Juego", y con ese nombre se arma el título de la ventana de filtros (`:578`). El combo "Canal" de esa misma ventana usa "Audio de la PC" para el mismo canal (`:558`), que es también el nombre de Ajustes › Audio.

- **Impacto:** la ventana de filtros del audio de la PC se titula "Filtros: Juego" y su combo dice "Audio de la PC".
- **Dirección:** un solo nombre para el canal.

### I15 · Baja · En "Otras cuentas" cambiar de plataforma conserva la clave de la otra, y "Mostrar" es global

`src/app/settings_ui.rs:566` y `:571-598`

- Al cambiar el lugar de un destino extra solo se actualizan `service` y `server` (`:587-590`): `target.key` queda con la clave de la plataforma anterior, y así se guarda y se envía.
- `second_accounts` recibe un único booleano (`shown_keys.iter().any(…)`, `:566`), así que mostrar la clave de un destino principal destapa también las de todas las cuentas extra.
- **Dirección:** limpiar `target.key` al cambiar de servicio (o marcarlo como vacío) y guardar el "mostrar" por entrada.

### I16 · Baja · Cambiar de fuente pisa el nombre que el usuario le puso a la capa

`src/app/scene_ui.rs:340-350` (con `:1070`)

El nombre de una capa es editable en Propiedades (`:1070`), pero `set_scene_capture_label` lo reemplaza siempre por la etiqueta del tipo (`:349`). Se llama al elegir otra fuente (`:335`, `:863`) y cuando aparece la ventana que se estaba esperando (`src/app.rs:1012`).

- **Impacto:** un nombre propio ("Gameplay", por ejemplo) se pierde al cambiar la fuente de la capa.
- **Dirección:** reetiquetar solo si el nombre seguía siendo la etiqueta vieja.

### I17 · Baja · La vista previa del nombre de archivo usa la escena del borrador de Ajustes

`src/app/settings_ui.rs:425-429` (con `src/app.rs:1964-1965` y `:1199`)

La vista previa se arma con `c.scenes.get(c.active_scene)` del `draft`, que es una copia del config hecha al abrir Ajustes. La grabación real usa `self.config.scene().name` (`src/app.rs:1199`).

- **Disparador:** con Ajustes abierto, cambiar de escena con un atajo o desde la ventanita.
- **Impacto:** la vista previa muestra el nombre de la escena anterior. Guardar no revierte el cambio: `apply_settings` (`src/app.rs:1974-2062`) copia campo por campo y no toca `scenes` ni `active_scene`.
- **Dirección:** leer la escena activa de `self.config` para la vista previa.

### I18 · Baja · Un combo de Propiedades no escala con la interfaz

`src/app/scene_ui.rs:1108`

`combo(ui, "fit", …, 160.0)` es el único combo de `src/app/` con un ancho fijo sin `* scale(ui)`: los demás usan el `width` del helper o `360.0 * scale(ui)`.

- **Impacto:** con zoom de interfaz distinto de 1, el combo "Ajuste" queda angosto respecto de sus vecinos.
- **Dirección:** usar `width` o `160.0 * scale(ui)`.

### I19 · Baja · La ventana de filtros dibuja un cuadro con el canal anterior

`src/app/audio_ui.rs:572-598`

`audio_filters_window` fija `id` al entrar (`:573`) y, si el combo "Canal" devuelve otro, actualiza `self.audio_filters` (`:581-583`) pero sigue dibujando título, denoise y filtros con el `id` viejo hasta el cuadro siguiente.

- **Impacto:** un cuadro con el título y los controles de un canal y el combo en otro. Los cambios se aplican al canal correcto, porque el clic fue en el combo y no en el cuerpo.
- **Dirección:** recomputar `id` después de `channel_row`, o salir del cuadro tras cambiar de canal.

### I20 · Baja · `Com<T>` promete `Send` y `Sync` para cualquier `T`

`src/win/encoder.rs:55-60`

`unsafe impl<T> Send for Com<T> {}` y `unsafe impl<T> Sync for Com<T> {}` no acotan `T`. Hoy solo se envuelven interfaces COM y tipos de `mf`, pero cualquier `Com<Algo>` futuro cruza de hilo sin que el compilador avise.

- **Dirección:** limitarlo a los tipos concretos que se envuelven, o a `T: Send + Sync`.

### I21 · Baja · Comentarios que describen cosas que no existen

`src/win/capture.rs:225-226` y `:734`; `src/scene.rs:906` y `:992-993`; `src/win/mf.rs:839`

- "motion blur": no hay nada de motion blur en el compositor (solo `blur_fill`). Quedan dos comentarios en `src/win/capture.rs` y dos líneas de doc en `src/scene.rs`: la de `:906` documenta un campo que ya no está en `DrawLayer`, y la de `:992` quedó huérfana arriba de `on_canvas`.
- `src/win/mf.rs:839`: el doc de `Aac` dice "192 kbit/s AAC-LC out", pero `Aac::new` (`:847-853`) elige 96, 128, 160 o 192 kbps según `bitrate_bps`.

### I22 · Baja · Las segundas cuentas no se validan antes de salir al aire

`src/app.rs:1230-1244` (con `src/config.rs:524-538`)

El comentario dice "Cada lugar marcado necesita su clave: mejor saberlo antes de salir en uno solo", pero la validación recorre `stream.destinations()`, que devuelve un destino por plataforma (Twitch, YouTube) y mira solo la clave del principal o de la primera cuenta extra de esa plataforma (`extra_of`). Una segunda cuenta de la misma plataforma con la clave vacía sale al aire y falla al conectar, con el error recién en Estadísticas.
> **Verificación (Confirmado con matiz):** `start_extra` (`src/app/stream_ui.rs:116-127`) rechaza localmente la clave vacía en `parse_rtmp_url` antes de abrir red, pero igualmente no impide iniciar el directo y deja el error en Estadísticas.

### I23 · Baja · El error de `start_session` siempre habla de grabación

`src/app.rs:1485-1491`

Si `Session::start` falla, el aviso dice "No se pudo iniciar la grabación: …" también cuando se pidió transmitir o cuando se estaba por arrancar la repetición instantánea.

### I24 · Baja · Doble guardado de `settings.json` tras aceptar Ajustes

`src/app.rs:2057-2061` y `:2064-2081`

`apply_settings` guarda, pero no actualiza `saved_settings`; en el segundo siguiente `save_changed_settings` ve que el config serializado difiere y vuelve a escribir el archivo.

### I25 · Baja · `capture_excluded`: un doc que menciona un ajuste que no existe y un reintento que no ocurre

`src/app.rs:2133-2145` y `:2636-2646`

El doc de `apply_capture_visibility` dice "with the setting on, a running session excludes it", pero no hay ningún ajuste en `Config` que controle eso: la ventana se excluye siempre que hay sesión. Y `become_bar` fija `capture_excluded = true` aunque `exclude_from_capture` devuelva `false` (`:2640-2641`), así que `apply_capture_visibility` no vuelve a intentarlo, porque solo actúa cuando el flag cambia.

### I26 · Baja · El comentario del límite de H.264 menciona el nivel equivocado

`src/scene.rs:999-1004`

Dice "H.264 level 4.2's frame size (8192 macroblocks of 16 × 16)"; 8192 macroblocks es el MaxFS del nivel 4.0 (4.1 y 4.2 permiten 8704). El límite efectivo es más conservador que el que declara.
> **Verificación (Confirmado con matiz):** en ITU-T H.264 Tabla A-1, tanto el nivel **4.0 como 4.1** tienen MaxFS = 8.192 macrobloques; recién el nivel **4.2** sube a 8.704.

## Reminiscencias de código viejo

### R1 · El camino de CPU de `src/capture.rs` sobrevive solo por sus tests

`src/capture.rs:28`, `:48`, `:199`, `:239`

`recorded_area`, `next_preview_deadline`, `downscale` y `crop_rgba` tienen `#[cfg_attr(windows, allow(dead_code))]` y solo aparecen en `mod tests`. En Windows la vista previa se arma en GPU (`preview_loop`, `src/win/capture.rs:710-780`), con su propio `next_deadline` (`src/win/capture.rs:700-703`). Los cuatro tests de `downscale` (`src/capture.rs:325-385`) prueban código que ningún usuario ejecuta.
> **Verificación (Confirmado con matiz):** son 3 tests de `downscale` (uno `#[ignore]`) más la función auxiliar `reference_downscale`.

### R2 · Restos del port a Linux (borrado en `c209298`)

- 10 × `#[cfg_attr(windows, allow(dead_code))]`: `src/capture.rs` (×7), `src/camera.rs:127` y `:306`, `src/hotkeys.rs:18`.
- 2 × `#[cfg_attr(not(windows), allow(dead_code))]`: `src/app.rs:187`, `src/app/scene_ui.rs:1208`.
- Ramas `cfg!(windows)` que en Windows son constantes: `src/capture.rs:151`, `:159`; `src/app.rs:542`, `:915`, `:1162`, `:1423`, `:1612`, `:1892`.
- Comentarios que nombran Linux, GStreamer o Flatpak: `src/capture.rs:83-84`, `:102`, `:118`, `:150`, `:156`, `:190`; `src/audio.rs:818`; `src/camera.rs:174`, `:391`; `src/config.rs:774`, `:808`, `:877`, `:1381`, `:1851`; `src/mp4.rs:19`, `:376`, `:802`; `src/app.rs:88`, `:541`, `:2749`, `:4652`; `src/app/scene_ui.rs:23`; `src/media.rs:1-2`, `:37`, `:93`; `src/win/audio.rs:124`; `src/win/sys.rs:488`; `src/hotkeys.rs:13`, `:17`; `build.rs:5`.
- `src/app.rs:541` ("The Flatpak has no network access, for privacy; Linux users follow the Releases page.") describe una plataforma que el proyecto ya no tiene.
- `#[cfg(windows)]` que ya no separa nada en `src/rtmp.rs:781`, `:821`, `:872`, `:897`, `:907`, `:915`: fuera de Windows `connect` no compila igual, y `src/twitch.rs` usa `schannel` sin compuerta.

### R3 · Código de producción que solo usan los tests

- `#[cfg_attr(not(test), allow(dead_code))]`: `src/media.rs:240` (`part()`), `:408` (`has_streams()`), `:414` (`stream_ids()`), `:443` (`delay_flushing()`), `:943` (`DelayQueue::drain()`); `src/win/mf.rs:341` (variante `RateMode::PeakConstrainedVbr`, que el encoder nunca construye).
- `#[allow(dead_code)]` a secas: `src/perf.rs:97` (`current_kbps()`) y `:102` (`is_reduced()`).

### R4 · Estado de chunk RTMP que nadie lee

`src/rtmp.rs:929-937` y `src/rtmp.rs:1044-1067`

`InChunkState` mantiene `timestamp`, `timestamp_delta` y `msg_stream_id` por chunk stream, pero `RtmpMessage` solo expone `msg_type_id` y `payload`. Los tres campos se escriben en cada chunk y solo los lee el servidor de mentira de los tests (`src/rtmp.rs:1922-1941`).
> **Verificación (Confirmado con matiz):** el test solo lee `timestamp`; `timestamp_delta` solo alimenta `timestamp` dentro del parser y `msg_stream_id` no se lee en ningún lado (ni en tests).

### R5 · Superficie pública de `rtmp` que nadie usa

`src/main.rs:16` declara `pub mod rtmp`, y `amf0_encode_command`, `amf0_encode_value`, `Amf0Value`, `split_annex_b_nalus`, `build_avc_decoder_config` y `pack_flv_*` son `pub` aunque solo se usan dentro de `rtmp.rs` o en sus tests.

### R6 · Indentación corrida en `src/capture.rs`, huella de un refactor a medias

`src/capture.rs:103`, `:113`, `:119`, `:189`

`pub audio_tracks`, `pub video`, `pub fn video_bitrate` y `pub canvas` están con ocho espacios en vez de cuatro. No rompe nada, pero delata que el archivo se editó a mano cuando se sacó el código de Linux.

### R7 · `perf.rs` conserva la documentación de una función que no existe y un resultado que nadie lee

`src/perf.rs:5`, `:59-60` y `:97-105`

El comentario del módulo menciona un "GPU-overload check" que no existe en ningún lado del repositorio. `UploadCheck.required_kbps` y `measured_kbps` no los lee ningún llamador (`src/app/main_ui.rs:683-690` solo usa `check.enough`). `current_kbps()` e `is_reduced()` tienen `#[allow(dead_code)]` y solo aparecen en tests. En `src/dsp.rs:482-506`, `Ducker::process` devuelve la ganancia final en dB y su único llamador (`src/audio.rs:676`) descarta el valor.

### R8 · Estado y funciones que quedaron vacías en `src/win/`

- `src/win/compositor.rs:792-793`, `:812`, `:895`: `Stage.drawn` se incrementa y no lo lee nadie.
- `src/win/capture.rs:816-818`, `:826`, `:872-873`: `Session.source` y `Session.cursor` se guardan y no se leen (el cursor viaja como parámetro a `start_capture`).
- `src/win/capture.rs:935-937` + `src/app.rs:3040`: `refresh_preview_if_needed` tiene el cuerpo vacío y se sigue llamando en cada cuadro; su doc describe un diseño de vista previa que ya no existe.
- `src/win/hotkeys.rs:428-436` + `src/app.rs:1693-1704`: `take_error` siempre devuelve `None` y `take_unassigned` siempre vacío, así que la red de seguridad de push-to-talk de `src/app.rs:1693-1704` (avisar y apagar "Pulsar para hablar" si el escritorio no dio tecla) nunca se ejecuta. Hoy eso lo cubre `bind_hotkeys` (`src/app.rs:2084-2101`), que sí mira los `failed` de `bind`.
- `src/win/sys.rs:180`: `exclusive_fullscreen_running(_own_window)` recibe un parámetro que no usa (lo pasa `src/app.rs:3096`).

### R9 · Restos de un navegador de fuentes que no existe

- `src/app/scene_ui.rs:1678-1679`: el doc-comment del test `a_moved_or_resized_box_keeps_a_part_on_the_canvas` describe "The Font row as Properties shows it (a window, a scroll area, the grid), with a downloaded font and enough system fonts that the list scrolls". El test prueba `moved_box`, y la "Font row" de Propiedades es hoy un campo de texto con hint "Segoe UI" (`:1585-1591`).
- `src/scene.rs:376`: el doc de `TextItem.font_family` menciona fuentes "downloaded or imported in the Font Browser".

### R10 · `Config::profile` es un campo muerto con doc engañosa

`src/config.rs:922-923` y `:1042`

`pub profile: Option<String>` no se lee ni se escribe en ningún lado del proyecto (las únicas apariciones de `profile` fuera de ahí son variables de `EncodingProfile` en `src/app.rs` y un comentario en `src/win/mf.rs`), pero se sigue serializando en `settings.json`. Su doc lo describe como "The configuration profile in use (`profiles`)", que es otra cosa: `StreamConfig.profiles` es el mapa que recuerda el servidor y la clave de cada servicio.

### R11 · `SECONDS_MOVE_UP`: una constante y una rama que nunca se ejecutan

`src/config.rs:774-777` y `:806-817`

`pub const SECONDS_MOVE_UP: bool = true` con la guarda `if !SECONDS_MOVE_UP { return; }` en `move_seconds_up`, más los comentarios que explican por qué en Linux no se movía. El port ya no existe (R2).

### R12 · `export_with_settings`: código de test que documenta un export que la app no tiene

`src/config.rs:1123-1143` (con `:407` y los tests de `:1726-1769`, `:1942-1958`, `:2019-2032` y `:2382-2393`)

La función está bajo `#[cfg(test)]` y no tiene llamadores fuera de los tests: `export` no aparece en ningún otro lado de `src/`. La doc de `ExtraStreamTarget.key` (`:407`) dice "left out of exported settings" y cinco tests validan ese export.

## Verificaciones sin hallazgos

Las zonas marcadas con «revisor» las dieron por limpias los revisores por módulo; el resto lo comprobé yo.

- `cargo check` y `cargo clippy` para `x86_64-pc-windows-msvc` con todos los targets: **0 warnings**.
- **650 llamadas a `tr!`**: la misma cantidad de huecos `{}` en español y en inglés, y la misma cantidad de argumentos.
- **Campos de `config.rs`, `scene.rs`, `camera.rs`, `twitch.rs`, `audio.rs`, `tray.rs` y `hotkeys.rs`**: todos se usan fuera de su módulo, salvo `Config::profile` (R10), dos marcas de migración de un solo uso (`audio_setup`, `preview_fps_upgraded`) y `stream.profiles`, que se usa dentro de `config.rs` para recordar el servidor y la clave de cada servicio.
- **Compuertas de plataforma**: no queda ningún `#[cfg(not(windows))]`, `#[cfg(unix)]` ni `#[cfg(target_os)]`.
- **Informe de diagnóstico**: no expone claves ni tokens. `active_scene_sources` usa etiquetas fijas de tipo de fuente (`LayerKind::label`, `src/scene.rs:194-203`) y ningún mensaje de estado incluye una URL o una clave.
- **Actualizaciones**: el flujo de `src/update.rs` es coherente con `.github/workflows/release.yml`: el workflow reescribe la versión en `Cargo.toml` y `Cargo.lock` antes de compilar, y el MSI se publica como `mirilla-<versión>-windows-x64.msi`, que es exactamente el nombre que `parse()` busca.
- **`mp4.rs` contra entradas dañadas**: el escaneo de cajas no puede ciclar, `MAX_INDEX` y `parse_within` acotan la memoria y la profundidad, y el chequeo previo de `count` en `read_fragment` evita reservar miles de millones de muestras.
- **Chunking y parseo RTMP entrante**: cabeceras fmt 0 a 3, CSID extendido, timestamp extendido, `Set Chunk Size` y `Abort`; un chunk se toma solo cuando están todos sus bytes, así que una lectura parcial no deja el estado a medias.
- **Handshake y AMF0**: C0/C1/C2 correctos, decodificador con tope de profundidad y sin pánicos por longitudes o arrays.
- **Locks de `rtmp.rs` y `media.rs`**: `SharedStatus` no deadlockea, `Paced::held` se suelta antes de escribir, y el `StreamSink` usa `try_send` para no bloquear al encoder.
- **Tokens de Twitch**: se guardan sellados con DPAPI, el helper de exportación (solo de test, R12) los limpia, y `diag.log` sanea query strings, `Bearer`, `oauth` y el usuario de Windows antes de guardar.
- **Persistencia de `settings.json`** (revisor): base64 propio con round-trip y padding probados (`src/config.rs:1409-1447`); `write_replacing`, `new_file`, `first_instance` y `try_lock` (`:1451-1487`); un archivo ilegible se aparta como `.json.bad` en vez de reemplazarse por defaults.
- **Clamps de `within_range`** (revisor): `replay_seconds`, `fps`, `preview_fps`, volúmenes, bitrates, canales y pistas, `app_audios`; del lado de escenas, unicidad de ids, `move_item`, `Crop::clamped`/`then`, `place_content`, `effective_crop`, `placed` con `flip_h`, `localize_default_names`, `Quality::bitrate`, `canvas_size`, `Resolution::apply`/`clamped`, `Region::fit`, `sanitize_file_name`/`file_stem` y `SplitMode`.
- **Atajos** (revisor): el orden y la cantidad de `Hotkeys::slots` (11) coinciden con `hotkey_actions` y `SCENE_HOTKEY_IDS` (6), y las combinaciones repetidas se descartan al armar los bindings (`src/app.rs:107-134`).
- **`src/tray.rs`** (revisor): pintado de icono, badges, desaturación y tests de `TrayState`, más allá de F51.
- **`fuzz/`**: el target `repair` (16 líneas) alimenta `mp4::repair_in_memory` con archivos arbitrarios, que es la entrada que ya se revisó en `mp4.rs`; el manifiesto es un workspace aparte y las semillas salen de los tests unitarios.

## Hallazgos descartados al verificarlos

- **"Al pausar, el último fotograma anterior a la pausa se queda con toda la pausa como duración"** (`src/media.rs:713-721`). No se sostiene: `write_shifted` (`src/media.rs:670-680`) resta `skipped` antes de llamar a `Paced::write`, así que el keyframe de reanudación llega con tiempo `file_end` y el fotograma retenido se escribe con su propia duración, no con la pausa.
- **"`trun.data_offset` se interpreta siempre con signo"** (`src/mp4.rs:397-402`). No es un error: en la especificación `data_offset` es siempre un entero con signo; solo `sample_composition_time_offset` depende de la versión, y eso el código ya lo maneja en `src/mp4.rs:437`.
- **"`WindowCapture::end` puede mandar `WM_QUIT` a un id de hilo reusado"** (`src/win/capture.rs:368-374`). No se sostiene: en Windows el id de un hilo no se reusa mientras el objeto del hilo siga vivo, y el `JoinHandle` que `end` todavía tiene abierto lo mantiene vivo hasta el `join` de la línea 373. El `PostThreadMessageW` a un hilo ya terminado solo falla.
- **"Guardar en Ajustes revierte el cambio de escena hecho con un atajo"** (`src/app/settings_ui.rs:428`). No se sostiene: `apply_settings` (`src/app.rs:1974-2062`) copia campo por campo y no toca `scenes` ni `active_scene`. Lo que queda es solo la vista previa desactualizada (I17).
- **"Al desmarcar el destino principal, `stream_to` no intercambia `name` ni `id`"** (`src/config.rs:586-592`). No tiene efecto: `name` siempre está vacío (se crea así en `:413` y `:551`, y no hay UI que lo escriba; solo lo pone un test), así que `ExtraStreamTarget::label()` (`:427-429`) deriva el nombre del servicio, que sí se intercambia.

## Cobertura

| Módulo | Estado |
| --- | --- |
| `src/capture.rs`, `src/main.rs`, `src/overlay.rs`, `src/diag.rs`, `src/update.rs`, `installer/`, `build.rs` | Revisados por mí, completos |
| `src/mp4.rs`, `src/media.rs`, `src/rtmp.rs`, `src/twitch.rs` | Revisados completos; hallazgos verificados por mí |
| `src/win/*` (10 archivos, 10.585 líneas) | Revisados completos; hallazgos verificados por mí |
| `src/audio.rs`, `src/dsp.rs`, `src/win/audio.rs`, `src/perf.rs` | Revisados completos; hallazgos verificados por mí |
| `src/app.rs` | Revisado completo; hallazgos verificados por mí |
| `src/app/*` (11 archivos) | Revisados completos; hallazgos verificados por mí |
| `src/config.rs`, `src/scene.rs`, `src/tray.rs`, `src/hotkeys.rs`, `src/win/hotkeys.rs` | Revisados completos; hallazgos verificados por mí |
| `src/camera.rs` | Revisado completo (producción 1-370; de 371 en adelante son tests); hallazgos verificados por mí |
| `fuzz/` | Revisado por mí (un target de 16 líneas) |
