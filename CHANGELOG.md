# Cambios

Acá se anotan los cambios de Mirilla que se notan al usarla. El formato sigue
[Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/). Lo que está planificado va en
[cambios.md](cambios.md), y las versiones de RustKam, el proyecto del que parte el código, en
[su historial](docs/historial-rustkam.md).

## [0.2.0] - 2026-12-30

### Cambios

- **Mirilla cambia de cara**: la mascota es Bolita, un robotito pixelado con cabeza de cámara. Es el ícono del programa, de la bandeja y de la barra de tareas, y prende su luz roja al grabar o transmitir. Los títulos van en letra de píxeles.
- **Cinco temas de color** en Ajustes › General, que se ven al toque: Bolita (el nuevo de entrada), Arcade, Portátil, Atardecer y Consola clara. Las alertas y el chat en pantalla usan siempre los colores de Bolita.
- **Cinco escenas que ya vienen hechas**: Empezamos pronto, Juego, Solo charlando, Ahora vuelvo y Terminamos, con su imagen y sus textos para cambiar. Una instalación nueva las trae; si ya usabas Mirilla, se agregan con el «+» de Escenas.
- **El mismo título para Twitch y YouTube.** Para YouTube hay que conectar la cuenta de nuevo, porque el permiso ahora incluye cambiar el título (antes era solo de lectura). Sin una transmisión en vivo ni una programada, el título se pone cuando empiece.
- **1440p a 60 fps solo para grabar**, en la lista Calidad. Si transmitís con esa opción puesta, el vivo sale con la última calidad que usaste para transmitir.
- **«Bajar cuando hablo» viene prendido** en cada programa o juego que agregues, y en «Sistema» en una instalación nueva. Lo que ya tenías no cambia.
- **Twitch se transmite cifrado (RTMPS)**, también si tenías guardada la dirección de fábrica.
- El plugin de Stream Deck usa los colores nuevos y Bolita.

El programa y el instalador pesan unos pocos cientos de KB más, por la letra y las imágenes. Cada imagen de escena ocupa unos 14 MB de memoria mientras se usa. Grabar en 2K gasta más placa y disco: unos 10 GB por hora en calidad Alta.

## [0.1.5] - 2026-12-29

### Cambios

- **La escena se elige de una lista desplegable**, arriba de la transición. Con más de tres o cuatro escenas, las demás quedaban cortadas y no había cómo llegar a ellas. La lista muestra también la tecla de cada una, y la tarjeta ocupa menos alto.
- **Botones para ordenar las escenas**, al lado de los de renombrar y eliminar. Antes estaba solo en el clic derecho.
- **Música en vivo que no queda en el VOD de Twitch**: cada audio tiene el botón «Con VOD / Sin VOD». Con «Sin VOD», Spotify (o el que sea) se escucha en el directo y Twitch no lo guarda en el video. En el micrófono está en sus propiedades. La grabación en la PC y YouTube no cambian. Si la música también se cuela por «Sistema», avisa.
- **El juego como un audio propio**: el «+» de Audio ofrece primero el juego que se captura en Fuentes. Si se cambia de juego en la fuente, el audio lo sigue.
- **«Sistema» en lugar de «Juego»** para todo lo que suena en la PC, que es lo que siempre captó. Se puede quitar de la lista, igual que el micrófono, y volver a agregar con el «+» sin perder su volumen.
- **Doble clic en un audio abre sus propiedades**: de dónde sale el sonido (el dispositivo o el programa), para verlo y cambiarlo, y sus filtros. También con el lápiz o el clic derecho.
- **La tarjeta de Audio quedó igual que las de Escenas y Fuentes**: mismo encabezado, mismos renglones. Ya no muestra el nombre del micrófono.
- **Con varios programas aparte, «Sistema» deja afuera primero al que no va al VOD.** Windows permite sacar uno solo.

### Arreglos

- **Un programa minimizado o en la bandeja, como Spotify, se puede elegir y se sigue escuchando.** Antes Mirilla lo buscaba por su ventana: al minimizarlo desaparecía de la lista y su sonido pasaba al de la PC.
- Un programa que se abre después se escucha a los 2 segundos; antes tardaba hasta 5.

## [0.1.4] - 2026-12-27

### Cambios

- **El título del stream se pone desde Mirilla**, al lado de la categoría en la pantalla grande, antes de empezar o en vivo. Se guarda con Enter o al salir del campo, y dice si quedó guardado o por qué no. Si el título cambió desde la página de Twitch, pregunta antes de pisarlo. No hace falta volver a conectar la cuenta si ya podías elegir la categoría. Probado con un canal real.
- **Sin la cuenta de Twitch conectada**, la pantalla grande ofrece conectarla para poner el título y la categoría.
- **Plugin de Stream Deck con íconos propios**: cada botón tiene su dibujo y se distingue de un vistazo si está grabando, en pausa, en vivo, mudo o en la escena activa.
- **Cuatro botones más**: pausar, captura, ventanita y chat.
- **Cada botón Escena elige la suya** en su pantalla de ajustes, de la lista que manda Mirilla. Si la escena se renombra o cambia de lugar, el botón la sigue; si se borra, avisa en vez de cambiar a otra.
- **El plugin dice por qué no anda**: sin conexión, el botón muestra «Abrí Mirilla», «Permití control» o «Sin conexión», y su pantalla de ajustes explica qué activar.
- **El informe de Diagnóstico cuenta cómo llega la imagen del juego**: por qué camino, en qué formato y cuántos cuadros oscuros se descartaron. También dice si cada pantalla está en SDR o en HDR. No anota nada por cada cuadro ni datos personales.

### Arreglos

- **Cuadros oscuros al abrir bolsos y menús del juego**: con el puntero a la vista, Windows a veces entrega una imagen suelta con los colores mal convertidos y sin el puntero. Mirilla ahora la reconoce en la placa de video y deja la anterior, en todas las formas de capturar. El arreglo de la 0.1.2 cubría solo un caso. Probado jugando, con «Capturar el cursor» prendido.
- **Mover el mouse con una ventana del juego abierta ya no vuelve a copiar la pantalla**: cuando Windows avisa que solo se movió el puntero, Mirilla lo dibuja sobre la última imagen buena.
- Una imagen que llega en sRGB, en 10 bits o en luz lineal (pantallas con HDR o con gestión de color) se pasa siempre a los colores normales, y el puntero se dibuja igual.
- Los emojis del título y del chat que se veían como un cuadrito ahora se ven, en un solo color.
- El permiso de Twitch se renueva antes de vencer. Antes, en una transmisión larga, cambiar la categoría podía fallar un rato.
- El plugin de Stream Deck de la 0.1.3 daba error al instalarse («category icon not defined»): a su `manifest.json` le faltaban todas las imágenes y el identificador (`UUID`). Ahora la CI y la publicación lo validan con la herramienta de Elgato, y con un error no sale. Probado en un Stream Deck real.
- El plugin lleva el mismo número de versión que Mirilla, para que Stream Deck reconozca cada actualización.
- Un botón ya no cambia de dibujo por su cuenta al tocarlo, que dejaba los colores al revés: muestra solo lo que confirma Mirilla.
- El plugin publicado ya no pide el modo de depuración de Node.

## [0.1.3] - 2026-12-26

### Cambios

- **Pantalla grande en tarjetas**: `Escena`, `Fuentes`, `Audio` y `Destinos / Calidad / Acciones` quedan separados en tarjetas con altura acotada; las escenas se desplazan en una sola fila horizontal, las fuentes muestran ícono por tipo y acento amarillo al seleccionarse (sin el texto «Se ve» repetido ni el deslizador «Tamaño»), el audio tiene scroll propio con el menú «+» abriendo hacia arriba, y «Grabar también» pasa junto a «Solo grabar».
- **Píldora única de avisos y errores en el encabezado**: los avisos y errores se agrupan en un desplegable flotante que se puede descartar sin empujar la vista previa.
- **Aviso compacto de chat en la ventanita**: con el chat cerrado, los mensajes nuevos asoman en una línea compacta (`270×36 px`) durante 4 segundos (con 8 segundos de enfriamiento antes del siguiente); hacer clic abre el chat completo.
- **Fuente nativa de Chat en pantalla**: nueva fuente «Chat en pantalla» (`LayerKind::Chat`) dibujada directamente por Mirilla (sin navegador) para mostrar los últimos mensajes del chat dentro del video.
- **Sonido opcional al entrar un mensaje de chat**: configurable en Ajustes › General (apagado de fábrica), suena suave solo para vos y queda excluido de la grabación y de la transmisión.
- **Chat de YouTube (solo lectura)**: conexión OAuth 2.0 de escritorio (loopback + PKCE S256, permiso `youtube.readonly`) desde Ajustes › Transmisión con ID de cliente propio en Avanzado; los mensajes se unifican en la ventanita (en coral `#ffb3a7`), disparan el toast/sonido y salen en la fuente «Chat en pantalla».
- **Control local para Stream Deck**: nuevo ajuste «Permitir control local (Stream Deck)» en Ajustes › General (apagado de fábrica) que abre el *named pipe* local `\\.\pipe\mirilla-control` (sin red), acompañado del plugin inicial en TypeScript (`streamdeck-plugin/`) con 5 botones (grabar, transmitir, micrófono, escena y guardar repetición).
- Se quitaron opciones repetidas: «Grabar también al transmitir» de Ajustes › General y «Vista previa» del menú «⋯» y del clic derecho.

### Arreglos

- Si una ventana con región elegida se achica y la región ya no cabe, se muestra en negro con aviso en lugar de exponer el resto de la ventana.
- El lienzo horizontal ya no estira a 16:9 cuando se elige ajuste manual «Estirar» sin activar «Estirar a 16:9».
- El bitrate propio de grabación ahora se guarda correctamente al aceptar Ajustes.
- Con multipista apagado se oculta la fila «Pistas» y todos los canales activos entran en la pista 1.
- Un campo inválido dentro de `stream`, `twitch`, `hotkeys` o `scenes` en `settings.json` ya no descarta el resto del objeto (claves, tokens o escenas).
- Si `settings.json` no se puede leer al arrancar (por ejemplo, bloqueado), Mirilla avisa y evita sobrescribirlo con valores por defecto.
- Cambiar de fuente en vivo ya no deja la sesión sin captura ni la corta cuando la ventana nueva ya se cerró; cambiar «Capturar el cursor» en el mismo monitor mantiene la duplicación de escritorio.
- El bitrate adaptable ahora funciona también por debajo de 1000 kbps y cuando se empieza a transmitir sobre una grabación o repetición en curso.
- Cambiar un atajo durante una sesión vuelve a registrarlo al cerrar Ajustes.
- Confirmar el fin de transmisión en modo tirita muestra la ventana si estaba oculta o minimizada; el cartel no queda colgado si la transmisión se corta con la grabación activa.
- Los avisos de estado repetidos vuelven a mostrarse tras 12 segundos, los errores de captura se conservan al terminar el guardado, y el diálogo de conflicto de transmisión explica el motivo real (códec, bitrate, CBR o fotogramas clave).
- Si una actualización termina de descargarse mientras hay una sesión activa, queda lista para instalar al terminar.
- Al recuperar una grabación interrumpida, los errores de lectura/permisos ahora avisan y conservan el pendiente; los archivos dañados avisan una sola vez.
- Pasar a lienzo vertical conserva el recorte manual de la captura.
- Los atajos globales escritos a mano en `settings.json` ya no aceptan letras sueltas ni `Shift+letra`, y se admite la tecla Menú.
- Una cámara que deja de responder se apaga en un hilo aparte al cerrarla para no congelar la ventana, y ya no se reabre en bucle si solo entrega un cuadro.
- Mejorada la recuperación de audio por defecto y del monitoreo al desenchufar dispositivos, el estado de la puerta de ruido en silencio y el puente de captura entre dos placas gráficas.
- Twitch ahora renueva el token según `expires_in` con reintento progresivo, agrega timeouts en WebSocket y reintenta traspasos `session_reconnect` sin soltar la conexión anterior al primer fallo.
- RTMP detecta todos los rechazos de publicación del servidor sin esperar timeout ni reintentar en bucle, y valida el límite de 24 bits en mensajes salientes.
- Al fallar la creación de una parte nueva en grabaciones partidas se vuelca el audio retenido en orden; se evita audio fuera de orden tras pausar y reanudar rápido y se acota la espera de keyframe.
- Si una actualización automática no llega a instalarse, Mirilla avisa al volver a abrirse en vez de borrar el instalador en silencio.
- Pulido de interfaz: nombre unificado «Juego» en el mezclador y la ventana de filtros, estado de ocultamiento más claro en reposo, manijas de tamaño correctas en Texto y Alertas, codificadores H.264 en Transmisión, vista previa de nombre de archivo actualizada y «Mostrar» independiente por cuenta extra.
- Al cambiar de plataforma en una cuenta extra se limpia la clave anterior; se validan todas las cuentas extra antes de salir al aire y las capas de imagen se recargan si el archivo cambia en disco.
- El monitoreo de audio ahora aplica desfase, ducking y limitador igual que las pistas grabadas.
- Abrir Ajustes o el menú de micrófonos enumera los dispositivos de audio en segundo plano para no trabar la interfaz.

## [0.1.2] - 2026-12-26

### Nuevo

- **La categoría de Twitch se elige desde Mirilla**, en la pantalla grande, también en vivo. Si ya tenías la cuenta conectada, desconectala y volvé a conectarla una vez en **Ajustes > Transmisión**, porque Twitch pide un permiso más.
- **Cambiar de micrófono sin cortar** la transmisión ni la grabación: tocá el nombre del micrófono en Audio. Ahora se ve cuál se está usando.
- **Botón «Filtros»** en Audio, con un ecualizador nuevo de graves, medios y agudos.
- **Brillo, contraste y saturación** para la cámara, en sus propiedades.
- **Programas que todavía no están abiertos:** elegí **Otro programa…** al agregar una ventana o un audio, y Mirilla lo toma cuando se abra. Si cerrás el juego, espera a que vuelva.

### Arreglos

- **La captura de pantalla ya no debería parpadear** al abrir menús o ventanas.
- **«Guardar como» y los demás cuadros que abre Mirilla** ya no salen en la transmisión ni en la grabación.
- **El aviso de placa al límite** aparece solo si se pierde más del 1 % de los cuadros, y ya no pide un tope de fps.
- Agregar o quitar el audio de un programa en vivo ya no deja mudo al juego.
- Si no se puede abrir la parte siguiente de una grabación larga, sigue en la que estaba.
- Al cerrar Mirilla en vivo sin conexión, la grabación se guarda primero.
- «Probar mi PC» no cambia la calidad si empezaste a transmitir mientras probaba.
- El chat de la ventanita deja lugar para los mensajes cuando hay una alerta.

### Se fue

- «Exportar los ajustes…» del menú «⋯».

## [0.1.1] - 2026-12-25

- **La cámara ya no queda congelada sin aviso.** Si deja de mandar imágenes por unos segundos, Mirilla la vuelve a abrir sola, sin cortar la grabación ni la transmisión. Si no vuelve, saca la imagen y te avisa. El diagnóstico anota cuándo pasó.
- **La ventanita es translúcida:** deja ver un poco del juego que tapa.
- **Los controles se cierran solos** a los 5 segundos de sacar el puntero de la ventanita. El chat queda como lo dejes.
- **El chat se lee mejor:** más espacio entre las letras, los renglones y los mensajes.

## [0.1.0] - 2026-12-25

Primera versión pública de Mirilla. Es para Windows de 64 bits: Windows 10 versión 2004 o más nuevo, o Windows 11.

### Qué trae

- **Ventanita flotante:** al empezar, la pantalla grande se achica a una tirita sobre el juego, con el tiempo, los controles y el chat. Mirilla le pide a Windows que no salga en la grabación ni en la transmisión.
- **Transmitir** a Twitch y YouTube, a los dos a la vez si querés, con reconexión y calidad que baja si la conexión no alcanza.
- **Grabar** en MP4 con la placa de video (H.264, HEVC o AV1), con pausa, repetición instantánea y fotos.
- **Escenas y fuentes:** pantalla, ventana o juego, cámara, imagen, texto y alertas de Twitch.
- **Audio** de la PC, del micrófono y de programas sueltos, con filtros y varias pistas.
- **Chat y alertas de Twitch**, solo para leer. Se conectan con un botón, desde Ajustes o desde el chat de la ventanita.
- **Atajos de teclado** que andan con el juego adelante.
- En español e inglés, con instalador o portable.

### Para tener en cuenta

- **Windows puede avisar al abrirla**, porque los archivos todavía no están firmados. Si aparece «Windows protegió su PC», tocá **Más información** y después **Ejecutar de todas formas**. Bajala solo de esta página.
- **No se probó con juegos que tengan anti-trampas.** No sabemos cómo reaccionan a una ventana que se oculta de la captura.
- **El chat y las alertas de Twitch no se probaron con una cuenta real.**
- La ventanita se ve sobre juegos en «ventana sin bordes», no en pantalla completa exclusiva.

[0.1.5]: https://github.com/sebasechazu/mirilla/releases/tag/v0.1.5
[0.1.4]: https://github.com/sebasechazu/mirilla/releases/tag/v0.1.4
[0.1.3]: https://github.com/sebasechazu/mirilla/releases/tag/v0.1.3
[0.1.2]: https://github.com/sebasechazu/mirilla/releases/tag/v0.1.2
[0.1.1]: https://github.com/sebasechazu/mirilla/releases/tag/v0.1.1
[0.1.0]: https://github.com/sebasechazu/mirilla/releases/tag/v0.1.0
