# Producto

Qué es Mirilla. Lo que se va decidiendo y lo que falta definir está en [cambios.md](cambios.md).

## Qué es

Un programa de Windows para grabar y transmitir juegos con un solo monitor. Muestra los controles y
el chat en una ventanita flotante que ve quien juega y no ve el público.

Es para que la baje cualquiera. Pide Windows 10 versión 2004 o más nuevo, o Windows 11.

El nombre viene de ahí: por la mirilla ves vos, y del otro lado no te ven.

## Los dos momentos

1. **Preparar:** una pantalla grande con vista previa. Ahí se acomodan el juego, la cámara y las demás fuentes, y se
   elige la configuración de la transmisión.
2. **En vivo o grabando:** al empezar, esa pantalla se transforma sola en la ventanita. Al terminar, vuelve la
   pantalla grande.

Un botón en la ventanita vuelve a la pantalla grande sin cortar la transmisión ni la grabación, y
desde ahí se vuelve a la ventanita. En vivo, el público no ve ninguna de las dos.

Se transmite solo a Twitch y YouTube.

La cámara puede salir en la transmisión como una fuente más. La ventanita no la muestra.

Al grabar sin transmitir, la ventanita va sin el estado de en vivo ni el chat.

El diseño de la ventanita está cerrado: es el de la [maqueta](https://sebasechazu.github.io/mirilla/).

## Identidad

- **Estética:** retro gamer de 32 bits (decidida el 30/12/2026).
- **La mascota:** Bolita, un robotito pixelado, redondo, con cabeza de cámara y la tapa del lente de boina.
- **Ícono:** la cara de Bolita, con la luz roja prendida al grabar o transmitir y apagada el resto del tiempo.
- **Colores:** cinco temas, que se eligen en Ajustes › General y se ven al instante: Bolita (violeta, celeste y fucsia, el
  de fábrica), Arcade, Portátil, Atardecer y Consola clara. El rojo de grabar y transmitir es `#d9142f` en todos. Las
  escenas, las alertas y el chat en pantalla usan siempre los de Bolita.
- **Letra:** los títulos en píxeles, con Jersey 15; el resto, Segoe UI.
- **Nombres:** el ejecutable, el instalador y la carpeta de datos se llaman Mirilla, separados de los de RustKam.

El programa se dibuja como la maqueta. Cómo está hecho, y cómo compararlos, en [DESIGN.md](DESIGN.md).

El plugin de Stream Deck (`streamdeck-plugin/`) no se publica en la tienda de Elgato: quien lo quiera lo baja del repositorio.

## El chat

Es solo para leer. Se puede colapsar: con el chat cerrado, una campanita muestra cuántos mensajes nuevos
entraron, se mueve con cada uno y asoma un aviso compacto de 1 línea durante 4 segundos (con 8 segundos de pausa
antes del siguiente). También se puede activar un sonido suave opcional en Ajustes (apagado de fábrica) que
queda excluido de la grabación y de la transmisión, y sumar la fuente nativa **Chat en pantalla** al video.

### Cómo se conecta

**Implementado:** Twitch (OAuth Device Code + EventSub WebSocket) y YouTube (OAuth 2.0 de escritorio por loopback + PKCE S256, `youtube.force-ssl` para leer el chat y cambiar el título, con ID propio en **Ajustes › Transmisión › Avanzado** para no compartir cuota global entre todos los usuarios). Ambos llegan al mismo chat en la ventanita y a la fuente **Chat en pantalla**.

Lo que sigue se leyó en la documentación oficial el 24/12/2026. No se probó nada.

| | Twitch | YouTube |
| --- | --- | --- |
| Quién inicia sesión | El usuario, con el permiso `user:read:chat`. Para cambiar el título y la categoría, también `channel:manage:broadcast` | Un chat público se lee [con una clave o con la cuenta](https://developers.google.com/youtube/v3/live/docs/liveChatMessages/streamList); uno privado o para miembros, solo con la cuenta |
| Cómo llegan los mensajes | Por una [conexión que queda abierta](https://dev.twitch.tv/docs/eventsub/handling-websocket-events/) | Por una conexión que YouTube cierra a los 10 segundos, más o menos, y hay que reabrir |
| Límite | [Por usuario](https://dev.twitch.tv/docs/eventsub/manage-subscriptions/): que la use más gente no lo gasta | [10.000 unidades por día](https://developers.google.com/youtube/v3/determine_quota_cost) para todo el programa, a 5 por pedido |
| Clave secreta | [No hace falta](https://dev.twitch.tv/docs/authentication/getting-tokens-oauth/) en un programa registrado como público | Google avisa que un programa de escritorio [no puede guardar secretos](https://developers.google.com/youtube/data/live/guides/auth/installed-apps) |

#### La cuenta de Twitch

- Mirilla está registrada en Twitch como aplicación pública, y su ID va en el programa (`CLIENT_ID` en `src/twitch.rs`).
  Quien publique su propia versión tiene que [registrar la suya](https://dev.twitch.tv/console/apps) y cambiarlo. Para
  probar otro sin compilar está **Ajustes › Transmisión › Avanzado › ID propio de Twitch**.
- Al tocar **Conectar** se abre Twitch en el navegador, y Mirilla muestra un código para comparar. No ve la contraseña.
- El permiso se renueva solo. Si Twitch lo da por terminado (se quitó desde la cuenta, o pasaron 30 días sin usarla),
  Mirilla avisa y ofrece conectar de nuevo.
- Si la conexión se corta, vuelve a intentar cada vez más espaciado, hasta una vez por minuto.
- Se puede conectar también en vivo. La página de Twitch sí la ve el público si se transmite la pantalla entera, y
  Mirilla lo avisa.

#### El título y la categoría

En la pantalla grande, uno al lado del otro, antes de empezar y también en vivo. Usan el mismo permiso: quien ya elegía la
categoría no tiene que volver a conectar la cuenta. Sebas lo probó en su canal el 27/12/2026 y anduvo bien.

El título es uno solo para Twitch y YouTube (la categoría es solo de Twitch). En YouTube va a la transmisión en vivo o, sin
ella, a la única programada; si no hay ninguna, espera a que empiece. Admite 100 letras. Quien tenía la cuenta conectada
con el permiso de solo lectura tiene que conectarla de nuevo.

- El título se guarda con Enter o al salir del campo, nunca con cada letra, y Escape deja el que estaba. Al lado dice si se
  guardó; si no, queda lo escrito, el motivo y **Reintentar**. Empezar a transmitir con un título a medio guardar lo guarda.
- Muestra el que tiene el canal, y lo vuelve a leer al volver a la ventana.
- Antes de mandarlo se fija que en Twitch siga el que se veía. Si cambió en otro lado, no lo pisa: ofrece **Poner el mío** o
  **Dejar el de Twitch**. No se fija durante el minuto siguiente a guardar uno, porque Twitch puede contestar atrasado.
- Se manda solo lo que cambia: el título no toca la categoría, ni al revés.
- Twitch [no acepta un título vacío ni de más de 140 letras](https://dev.twitch.tv/docs/api/reference/#modify-channel-information).
  Mirilla no los manda.

#### Para cuánta gente alcanza YouTube

Es una estimación: supone que cada pedido y cada reapertura cuestan 5 unidades. La documentación no aclara
cómo se cobra una conexión abierta.

| Cada cuánto llegan mensajes | Horas de chat por día, sumando a todos los usuarios |
| --- | --- |
| Al instante, reabriendo cada 10 segundos | Unas 5 y media |
| Cada 30 segundos | Unas 16 y media |
| Cada un minuto | Unas 33 |

Con mensajes cada 30 segundos son unas 8 personas que transmiten 2 horas.

#### Qué pide Google

- **Más cupo:** aprobar una [auditoría](https://developers.google.com/youtube/v3/guides/quota_and_compliance_audits)
  y mandar un formulario. No dicen cuánto tarda. Si la rechazan, se puede apelar.
- **Verificar el programa**, si pide un permiso sensible. Leer datos de la cuenta de YouTube casi seguro lo es,
  pero la documentación leída no lo dice. Piden una página de inicio en un dominio verificado, política de privacidad, un
  video y una explicación. Tarda [hasta 10 días](https://developers.google.com/identity/protocols/oauth2/production-readiness/sensitive-scope-verification).
- **Tope sin verificar:** [100 usuarios](https://support.google.com/cloud/answer/15549945) en toda la vida del
  proyecto. En modo de prueba, además, el permiso vence a los 7 días.
- **Un solo proyecto por programa:** las [políticas de YouTube](https://developers.google.com/youtube/terms/developer-policies)
  no dejan usar varios para juntar cupo.

#### Sin conectarse a la API

Mostrar en la ventanita la página de chat de cada plataforma no gasta cupo ni lleva claves. Los problemas:

- [YouTube](https://support.google.com/youtube/answer/2524549) y [Twitch](https://dev.twitch.tv/docs/embed/chat/)
  explican cómo ponerla en un sitio web. No dicen nada de un programa de escritorio.
- Para que la campanita cuente habría que sacar los mensajes de la página, y las políticas de YouTube
  prohíben extraer datos así.
- El chat se vería con el diseño de cada plataforma, no con el de Mirilla.

#### Las claves

- El identificador de Twitch [es público](https://dev.twitch.tv/docs/authentication/register-app) y puede estar en
  el repositorio. No se crea ningún secreto.
- YouTube prohíbe poner sus credenciales en proyectos de código abierto. Se guardarían en los secretos de
  GitHub y se agregarían recién al compilar. Aun así, quien abra el ejecutable las puede encontrar.
- El permiso de cada usuario se guarda cifrado en su propia computadora y nunca va al repositorio.

## Las escenas y las fuentes

- Una **escena** es lo que ve el público en un momento, como «Jugando» o «Charla». Cada una tiene sus propias fuentes.
- Una **fuente** es cada cosa que se muestra: pantalla, ventana o juego, cámara, imagen, texto y alertas.
  Puede haber varias a la vez, y la de más arriba en la lista tapa a las de abajo.
- Las escenas y las fuentes se agregan con un + en la pantalla grande. Ahí también se quitan y se ordenan, y se
  renombran las escenas.
- La escena que se ve se elige de una lista desplegable, arriba de la transición: entran todas, hasta 32, y cada una
  muestra su tecla si la tiene.

El código heredado ya permite agregar, quitar y ordenar las dos cosas (`src/app/scene_ui.rs`).

### Las cinco escenas que vienen hechas

| Escena | De atrás para adelante | La imagen |
| --- | --- | --- |
| Empezamos pronto | Imagen, texto | Fondo completo |
| Juego | Juego, cámara, imagen | Marco transparente, con el hueco de la cámara abajo a la derecha |
| Solo charlando | Imagen, cámara, chat, texto | Fondo con un lugar para la cámara y otro para el chat |
| Ahora vuelvo | Imagen, texto | Fondo completo |
| Terminamos | Imagen, texto | Fondo completo |

- Una instalación nueva trae las cinco. Quien ya tenía escenas las agrega con el +.
- El texto no está dibujado en la imagen: es una fuente de Texto, que cada uno cambia.
- Las imágenes van adentro de `mirilla.exe` y se copian a la carpeta de datos, en `escenas`.
- En el lienzo vertical la imagen va entera y centrada, en una franja sobre fondo violeta, y no se puede arrastrar. En
  Juego no se usa el marco.

### Las alertas

**Decidido:** Mirilla dibuja sus propias alertas, y las fuentes de navegador se sacan del todo. Arrancan por Twitch; las
de YouTube vendrían después, igual que el chat.

- **Por qué:** hoy cada fuente de navegador abre su propio Edge escondido (`src/browser.rs`). Quieta casi no usa
  procesador, según sus autores, pero ocupa memoria mientras está prendida.
- **Qué se pierde:** las alertas y los adornos hechos en páginas como StreamElements o Streamlabs, y las donaciones que
  pasan por ellas. También cualquier otra página web o archivo HTML como fuente.

Las cuatro que van se pueden leer con la conexión elegida para el chat. Según la documentación oficial de Twitch, leída
el 24/12/2026 y sin probar:

| Alerta | Aviso de Twitch | Permiso |
| --- | --- | --- |
| Suscripciones, también regaladas | [`channel.chat.notification`](https://dev.twitch.tv/docs/eventsub/reference/chat/) | El del chat, `user:read:chat` |
| Raids | `channel.chat.notification` | El del chat |
| Bits | [`channel.chat.message`](https://dev.twitch.tv/docs/eventsub/reference/chat/), que dice cuántos trae | El del chat |
| Seguidores | [`channel.follow`](https://dev.twitch.tv/docs/eventsub/reference/channel/) | Uno más: `moderator:read:followers` |

- Los avisos de un usuario que dio permiso [no gastan cupo](https://dev.twitch.tv/docs/eventsub/manage-subscriptions/).
- **A comprobar:** que quien transmite pueda dar el permiso de seguidores en su propio canal con el inicio de sesión
  de un programa público, y que en un chat compartido no salgan alertas del otro canal.

## Los ajustes

Se abren con el engranaje de la pantalla grande. En la ventanita no están: se entra agrandando.

**Decidido:** lo de todos los días a la vista, con el codificador incluido, y lo técnico plegado en «Avanzado», como en
la maqueta.

| Página | A la vista | Avanzado |
| --- | --- | --- |
| General | Colores, idioma, bandeja, notificaciones, preguntar antes de empezar o terminar, grabar también al transmitir, seguir grabando al cortar, buscar versiones nuevas al abrir | – |
| Transmisión | Twitch y YouTube con su clave, codificador, reconexión | Bitrate de video y de audio, control de tasa, keyframes, retraso |
| Grabación | Codificador, carpeta, calidad, formato, repetición instantánea | Códec, placa de video, bitrate propio, nombre del archivo, dividir el archivo |
| Audio | Sistema, micrófono, quitar el ruido | Por dónde escucharse, varias pistas, filtros de cada canal |
| Video | Resolución (nativa, 1440p, 1080p, 936p, 720p, 480p o personalizada) y fps (24, 30, 60 o 120), iguales a la calidad de la pantalla grande | Lienzo, diseño vertical, fps de la vista previa |
| Atajos | La lista, con la tecla de cada uno | – |

Mientras se graba o se transmite no se pueden cambiar Transmisión, Grabación ni Video. Hoy el código heredado bloquea
todas las páginas.

**El codificador** está en Transmisión y en Grabación con el mismo valor, porque las dos comparten uno solo: Automático,
NVIDIA (NVENC), AMD (AMF), Intel (Quick Sync) o Procesador. La maqueta los muestra todos. El programa lista solo los
que Windows encuentra en esa PC, más Automático y Procesador (`encoder_rows` en `src/app/output_ui.rs`). Al elegir
Procesador se ve ahí el aviso de que gasta más.

### Lo que se queda del código heredado

- **Resoluciones y fps:** todas las de hoy. Las fijas solo achican; para agrandar está la personalizada.
- **Grabar en 2K:** la lista Calidad de la pantalla grande ofrece «1440p a 60 fps, solo para grabar». El video se arma una
  sola vez: si se transmite con esa opción, el vivo y la grabación salen con la última calidad usada para transmitir. Si ya
  se graba en 2K y se empieza a transmitir, la grabación sigue en otro archivo. Con una pantalla más chica que 2560×1440
  no se agranda.
- **Bajar cuando hablo:** viene prendido en cada programa o juego que se agrega, y en «Sistema» solo en una instalación
  nueva (-32 dB del micrófono, baja 10 dB). Con parlantes, el juego puede entrar por el micrófono y bajarse solo.
- **Los audios:** Sistema (todo lo que suena en la PC), micrófono, y hasta 8 programas contando el juego, cada uno con su
  volumen. Detalle en «La tarjeta de Audio».
- **Qué no queda en el VOD de Twitch:** cada audio tiene «Con VOD / Sin VOD» en su renglón; el micrófono, en sus propiedades.
  Detalle en «El audio del VOD».
- **Filtros de audio por canal:** mezclar a mono, puerta de ruido, ecualizador, compresor, bajar el canal al hablar, desfase,
  escucharlo y pistas. Quitar el ruido sigue siendo solo del micrófono.
- **Transición entre escenas:** corte, o fundido de 150, 250, 500 o 1000 ms. Se usa también al cambiar en vivo.

### La tarjeta de Audio

Pedido por Sebas el 29/12/2026: que se maneje como en OBS y sea más minimalista.

- Cada renglón es un audio: ícono, nombre, volumen con su medidor y un solo botón. El encabezado es el mismo de Fuentes: + para
  agregar, lápiz para las propiedades y tacho para quitar. Se puede quitar cualquiera, también Sistema y el micrófono; al volver
  a agregarlos conservan su volumen y sus filtros.
- **Doble clic abre las propiedades:** el dispositivo o el programa de donde sale el sonido, para verlo y cambiarlo, y los filtros.
- **El juego es un audio propio:** el + lo ofrece primero cuando hay una ventana en Fuentes. Sigue a la ventana capturada en la
  escena activa; si esa escena no tiene ninguna, a la de otra escena, para que no se calle al pasar a una de charla.
- Los programas se encuentran por su proceso y por tener el sonido abierto en Windows, no por su ventana: minimizados o en la
  bandeja también aparecen y se siguen escuchando (`src/win/programs.rs`).
- Para mandar solo el juego y la música, sin el resto de la PC: quitar Sistema, y agregar Juego y Spotify.

### El audio del VOD

Pedido por Sebas el 29/12/2026: que Spotify se escuche en el directo y no quede en el video que guarda Twitch.

- Se manda a Twitch una segunda pista de audio, igual a la del directo pero sin los canales marcados, y Twitch la guarda como
  el audio del VOD. Es el mismo mecanismo de la [Twitch VOD Track de OBS](https://obsproject.com/kb/twitch-vod-track-guide).
  En la documentación de Twitch no se encontró el formato: se siguió el que usa OBS (`expect_vod_audio` y `pack_vod_audio` en `src/rtmp.rs`).
- La pista se arma solo si hay algo marcado y Twitch está tildado. Cuesta un codificador de audio más y la subida de otra
  pista de audio (160 kbps de fábrica). Sin nada marcado, todo sigue como antes.
- YouTube recibe el audio del directo, con la música, y la grabación en la PC también la tiene.
- Lo que se marca durante una transmisión que empezó sin esa pista vale desde la próxima, y se avisa. Si ya la tenía, vale al
  instante.
- «Sistema» es todo lo que suena en la PC menos un programa, porque Windows deja sacar uno solo: se saca primero el marcado. Con
  dos programas aparte, o con una salida elegida a mano en «Sistema», alguno entraría igual por ahí, y se avisa que conviene
  quitar «Sistema».
- Un programa que se abre con la transmisión en curso tarda hasta 2 segundos en pasar a su canal; en ese rato suena por
  «Sistema», si está.
- **Sin comprobar:** el resultado en un VOD real. Twitch guarda videos solo si están activados en el canal.

### Lo que se saca, y qué se pierde

- **Perfiles:** ya no se pueden guardar varias configuraciones ni importarlas o exportarlas. Queda una sola.
- **Prender la repetición al abrir:** hay que prenderla a mano o con su atajo cada vez que se abre el programa.
- **Grabar con los ajustes de la transmisión:** viene apagado. Servía para empezar a transmitir con una grabación en
  curso sin reiniciarla. Sin eso, si la grabación no sirve para transmitir (otro códec, bitrate más alto que el de la
  transmisión, bitrate variable o keyframes a más de 4 segundos), el programa pregunta y, si se acepta, guarda la
  grabación y la sigue en un archivo nuevo (`start_streaming`, `stream_conflict` y `restart_for_stream` en
  `src/app.rs`). Si sirve, no se corta. Empezando por la transmisión tampoco: las dos usan el mismo video.
  **Decidido:** queda así.

### Las versiones nuevas

**Decidido:** Mirilla busca sus versiones en su propio GitHub, nunca las de RustKam. Viene apagado y nunca instala sin
preguntar. El código heredado ya viene apagado e instala solo si se lo piden, pero mira el GitHub de RustKam.

Qué hay que cambiar cuando se toque el programa:

- **`src/update.rs`:** las tres direcciones (`LATEST`, `DOWNLOADS` y `download_page`), el nombre del instalador que acepta,
  la carpeta donde busca si está instalado, el archivo temporal y sus pruebas.
- **`.github/workflows/release.yml`:** el nombre del ejecutable, del instalador y del zip, los títulos y la dirección de las
  licencias. Los nombres tienen que ser los mismos que espera `src/update.rs`.
- **`installer/`:** nombre, carpeta y un código de actualización propio (`UpgradeCode`), para no reemplazar a RustKam.
- **Hecho.** `release.yml` publica cada etiqueta `v*` con las notas de su sección en `CHANGELOG.md`.

### Ocultarse de la captura

**Decidido:** queda siempre prendido, sin opción para apagarlo, así la configuración nunca se ve por error.

- Hoy viene prendido y se puede apagar en Ajustes (`hide_from_capture` en `src/config.rs`).
- Hoy oculta la ventana solo mientras Mirilla graba o transmite (`apply_capture_visibility` en `src/app.rs`).
- **Qué se pierde:** quien quiera grabar un tutorial de Mirilla no va a poder mostrarla grabando o transmitiendo.

## La tirita

La ventanita es una tirita de una sola línea que abre lo que se le pide, y nada más. Así tapa lo menos posible.

| Zona | Qué muestra | Qué abre |
| --- | --- | --- |
| Izquierda | El punto rojo y el tiempo | Los controles: terminar, pausar, micrófono, foto, escena y agrandar |
| Derecha | La campanita y los mensajes nuevos | El chat |

- Tocar una zona abre su parte, y tocarla de nuevo la cierra. Pueden estar las dos abiertas, pero un toque nunca
  abre las dos.
- Los controles se cierran solos a los 5 segundos de sacar el puntero de la ventanita. El chat no: abierto sirve para ver
  quién escribe.
- Toda la ventanita es translúcida (80 % opaca), para dejar ver un poco del juego.
- La tirita está siempre a la vista y no cambia de lugar. Las partes se abren hacia abajo o, si está en la mitad de
  abajo de la pantalla, hacia arriba.
- La zona abierta queda marcada. Con el chat abierto la campanita no cuenta.
- Si algo anda mal, aparece una señal al lado del tiempo: micrófono silenciado, grabación en pausa, cuadros
  perdidos o poco disco. Tocarla abre los controles.
- Al solo grabar no está la zona del chat.
- El botón de escena está solo si hay más de una. Muestra las escenas por nombre, con la actual marcada, y elegir una
  la cambia sin cortar la transmisión ni la grabación.
- Arrastrarla la mueve, y no cuenta como un toque.
- Al empezar se ve la tirita sola, con todo cerrado.

Lo que tapa en la maqueta, sobre una pantalla de 1920×1080:

| | Al transmitir | Al solo grabar |
| --- | --- | --- |
| La tirita sola | 0,5 % | 0,3 % |
| Con los controles | 3,4 % | 3,2 % |
| Con el chat | 6,1 % | – |
| Con las dos partes | 9,0 % | – |

## La ventanita sobre el juego

**Decidido:**

- Mirilla recomienda jugar en «ventana sin bordes» y avisa si la ventanita no se puede ver.
- Tocarla no saca al juego de foco, y todos sus controles tienen un atajo de teclado.
- Antes de publicarla se prueba con juegos que tengan anti-trampas.

Leído el 24/12/2026. **Probado en la PC de Sebas** (25 y 26/12/2026): la forma, arrastrarla y que el público no la vea,
con Valorant y con Call of Duty. Con Call of Duty también en pantalla completa; no se sabe si era la exclusiva.

### Si se ve

| Modo del juego | Qué pasa |
| --- | --- |
| Ventana, o ventana sin bordes | Se ve. El juego comparte la pantalla con Windows |
| Pantalla completa, con las optimizaciones de Windows | Debería verse. Windows [lo corre como ventana sin bordes](https://devblogs.microsoft.com/directx/demystifying-full-screen-optimizations) aunque el juego crea que no |
| Pantalla completa exclusiva | No se ve. El juego se queda con toda la pantalla |

- Las optimizaciones de Windows se pueden apagar en cada juego, y no alcanzan a todos: el código heredado nombra a
  Minecraft Java como uno que usa la pantalla exclusiva. Por eso no hay que contar con ellas.
- El código heredado ya tiene un aviso chico que flota con esta misma técnica. Un comentario de sus autores dice que
  queda arriba de todo, menos de la pantalla completa exclusiva (`src/win/sys.rs`).
- El modo sin bordes rinde [casi igual](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/for-best-performance--use-dxgi-flip-model)
  en juegos modernos, según Microsoft. En Windows 11, una
  [opción de Windows](https://support.microsoft.com/en-us/topic/3f006843-2c7e-4ed0-9a5e-f9389e535952) mejora los de
  DirectX 10 y 11. Tener algo encima puede costar un poco de rendimiento; cuánto, hay que medirlo.
- Los programas que se ven en pantalla completa exclusiva lo logran metiéndose en el dibujo del juego. Microsoft
  avisa que eso trae problemas de estabilidad y con los anti-trampas. Mirilla no debería hacerlo.

### El aviso

Si el juego toma toda la pantalla, tampoco se vería un aviso encima. Por eso tiene que salir antes de empezar, en
la pantalla de preparar. Si el juego cambia de modo después, el aviso recién se ve al salir del juego.

Windows [informa](https://learn.microsoft.com/en-us/windows/win32/api/shellapi/ne-shellapi-query_user_notification_state)
cuando hay un juego de Direct3D en pantalla completa exclusiva. Para los que usan otra cosa, como OpenGL, hay que
ver cómo detectarlo.

### Si Windows no logra ocultarla

**Decidido:** lo que el público nunca tiene que ver es la configuración.

- **La ventanita, con el chat y los controles, se muestra igual:** no tiene nada sensible. Mirilla avisa antes de
  empezar que el público la puede ver.
- **Ajustes y la pantalla grande no se abren** en vivo ni grabando, porque ahí están las claves y las fuentes. Agrandar
  avisa, y no la abre hasta terminar.
- Mirilla lo comprueba antes de achicarse. Si se logra ocultar, que es lo normal, todo sigue como en la maqueta.

### Los atajos de teclado

**Decidido:** andan con el juego adelante, y cada uno se cambia en Ajustes. Las escenas van con
`Ctrl+Shift`, y todo lo demás con `Ctrl+Alt`.

| Tecla | Qué hace | En el programa hoy |
| --- | --- | --- |
| `Ctrl+Alt+R` | Empezar o terminar de grabar | Está, con esa tecla |
| `Ctrl+Alt+P` | Pausar o seguir grabando | Está, con esa tecla |
| `Ctrl+Alt+T` | Empezar o terminar de transmitir | Está, sin tecla |
| `Ctrl+Alt+V` | Agrandar o volver a la ventanita | Falta |
| `Ctrl+Alt+C` | Abrir o cerrar el chat | Falta |
| `Ctrl+Alt+M` | Silenciar el micrófono | Está, sin tecla |
| `Ctrl+Alt+F` | Sacar una foto | Está, sin tecla |
| `Ctrl+Shift+1`, `2`, `3` | Cambiar a esa escena, por su lugar en la lista | Está para las primeras seis, sin tecla |

Quedan sin tecla abrir o cerrar los controles (falta en el programa), pulsar para hablar, prender la repetición,
guardarla y las escenas 4 a 6.

**Para probar en el programa:**

- **AltGr:** en Windows, [`Ctrl+Alt` equivale a AltGr](https://devblogs.microsoft.com/oldnewthing/20040329-00/?p=40003),
  y un atajo puede tapar un símbolo mientras Mirilla está abierta. Según los teclados que publica Microsoft, en el
  [latinoamericano](https://learn.microsoft.com/en-us/globalization/keyboards/kbdla) ninguna de estas letras tiene
  símbolo, y en el de [España](https://learn.microsoft.com/en-us/globalization/keyboards/kbdsp) tampoco. En el de España sí
  lo tienen `1`, `2` y `3` (`|`, `@` y `#`): por eso las escenas van con `Ctrl+Shift`. Falta probarlo, y mirar los
  teclados de otros idiomas.
- **Otro programa ya usa la combinación:** Windows
  [no deja registrarla](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-registerhotkey). Hoy ese atajo no
  anda y los demás sí. El programa lo avisa con un texto en su ventana y no vuelve a probar solo hasta que se cierran
  los Ajustes o se abre de nuevo (`bind_hotkeys` en `src/app.rs`, `bind` en `src/win/hotkeys.rs`). Con la ventanita ese
  texto no se ve: conviene avisarlo antes de empezar.

### El clic y el foco

- Una ventana común le saca el foco al juego. En pantalla completa exclusiva, perderlo
  [corta el dibujo del juego](https://learn.microsoft.com/en-us/windows/uwp/graphics-concepts/lost-devices), y muchos se
  minimizan (esto último es una suposición).
- Se puede evitar: Windows permite una ventana que
  [recibe el clic sin tomar el foco](https://learn.microsoft.com/en-us/windows/win32/inputdev/wm-mouseactivate).
- Queda otro problema: muchos juegos esconden o atrapan el mouse, y ahí no se llega a la ventanita. Para eso van
  los atajos de teclado.

### Los anti-trampas

- No se encontró una regla oficial contra una ventana así. [BattlEye](https://www.battleye.com/support/faq/) dice que en
  general acepta las que no son trampas, salvo que el juego decida otra cosa, y que puede echar de la partida sin
  bloquear la cuenta. [Riot](https://support.riotgames.com/riot/events/third-party-applications) no habla de este caso y
  aconseja no usar un programa si hay dudas.
- **El riesgo propio de Mirilla:** algunas trampas también se esconden de la grabación. Un
  [análisis independiente](https://ssno.cc/posts/reversing-tac-1-4-2025/) cuenta que el anti-trampas de Call of Duty
  registra las ventanas encima del juego y si están ocultas para la captura. No dice que eso alcance para un bloqueo.
- **Probado:** con Valorant y con Call of Duty, que usan anti-trampas distintos, anduvo sin problemas en la PC de Sebas.
- Nadie puede asegurar que no pase nada. Ayuda no tocar el juego ni leer su memoria, firmar el programa, probar primero
  con los juegos más usados y avisarle al usuario.

## Rendimiento

**Decidido:** la optimización es fundamental. Mirilla tiene que andar bien en PCs modestas.

**La PC de medida:** 8 GB de memoria, sin placa de video aparte, transmitiendo en 720p a 30 fps. Es la meta para probar.
Todavía no se midió, así que no es un requisito cumplido.

**También decidido:**

- **Alertas sin navegador:** las [dibuja Mirilla](#las-alertas).
- **Calidad que se adapta:** si la conexión no alcanza, baja un rato y después vuelve.
- **Probar la subida:** «Probar mi PC» mide también la subida, y dice si alcanza para las plataformas marcadas.
- **Placa al límite:** si el juego la usa toda, y se pierde más del 1 % de los cuadros, Mirilla avisa y sugiere
  bajarle los gráficos al juego.
- Con la ventanita, la vista previa se apaga: esa imagen no se arma. Vuelve al agrandar.
- La tirita se redibuja solo si cambia algo, como el tiempo, un mensaje o una señal.
- Mirilla avisa si el video lo codifica el procesador en lugar de la placa de video.
- **Calidad recomendada:** antes de empezar, una prueba corta de la PC elige entre 1080p y 720p, a 60 o 30 fps. La
  persona puede cambiarla.
- **Prioridad al grabar:** pedirle a Windows que no frene a Mirilla cuando el juego usa toda la placa, para perder
  menos cuadros. La contra es que puede sacarle fps al juego. Se mide antes de dejarlo de fábrica.
- **Sin desenfoque de movimiento:** se saca, porque carga la placa.

Para saber cuánto se gana se miden los fps del juego con y sin Mirilla, en la misma escena y con la misma calidad.

Leído en el código heredado el 24/12/2026. Cuánto se gana no está medido: hay que medirlo cuando exista.

- **Vista previa:** se arma hasta 30 veces por segundo de fábrica, cuando la imagen cambia
  (`preview_loop` en `src/win/capture.rs`). Se apaga con la ventana minimizada o desde los ajustes (`logic` y
  `preview_hidden` en `src/app.rs`). La ventanita no es una ventana minimizada, así que no se apagaría sola.
- **Redibujado:** con sonido, los medidores hacen redibujar la ventana unas 15 veces por segundo. Sin sonido, al
  grabar o transmitir, son 4 (`repaint_interval` en `src/app.rs`). La tirita no lleva medidores.
- **Codificador:** en automático prueba primero la placa y, si ninguna arranca, sigue con el procesador
  (`src/win/mf.rs`). Hoy la barra de estado muestra el nombre corto del que se usa, que no alcanza como aviso.
- **Calidad:** hoy el programa sugiere bajar la resolución o los fps recién cuando ya perdió cuadros (`src/app.rs`).
- **Prioridad:** está la opción «Prioridad alta al grabar o transmitir», apagada de fábrica.
- **Desenfoque de movimiento:** viene apagado (`MotionBlur` en `src/scene.rs`), así que sacarlo ahorra solo a quien lo
  prendería. El dibujo está en `src/win/compositor.rs`.
- **Conexión:** con la conexión saturada se descartan cuadros hasta el próximo cuadro clave, y nada baja la calidad sola
  (`Congestion` en `src/rtmp.rs`). La calidad se fija al abrir el codificador (`src/win/mf.rs`).
- **Destinos:** se codifica una sola vez, pero cada destino tiene su conexión (`src/app/stream_ui.rs`). Con Twitch y
  YouTube a la vez, el video se sube dos veces.
- **Placa:** hoy el programa cuenta los cuadros que el codificador no llegó a hacer, pero no mira cuánto se usa la placa.
- **Lo que ya está bien:** transmitir y grabar a la vez usan un solo codificador (`src/app.rs`). Sebas lo probó en su PC el 26 y el 27/12/2026 y anduvo bien.

### Para hacer la calidad que se adapta

- El codificador de Windows [permite cambiar la calidad](https://learn.microsoft.com/en-us/windows/win32/medfound/h-264-video-encoder)
  mientras codifica, desde Windows 8, sin cortar el video. **A comprobar** con NVIDIA, AMD e Intel: esa página lo dice del
  codificador del propio Windows, no de los de cada placa.
- Como el video se codifica una sola vez, al bajar la calidad baja para todo: la otra plataforma y también la grabación.
  **Decidido:** se acepta, por ese rato. Hacer dos videos a la vez le pesaría más a una PC modesta.

### Para medir la subida

- YouTube [recomienda](https://support.google.com/youtube/answer/2853856) dejar libre un 20 % de la subida. La cuenta es la
  calidad de cada plataforma, sumadas, más ese 20 %. Con los 4500 kbps de fábrica y dos plataformas, unos 11 Mbps.
- Para 1080p a 60 fps, Twitch [recomienda](https://help.twitch.tv/articles/en_US/Knowledge/broadcasting-guidelines) 6 Mbps, y
  YouTube [recomienda 17 y pide 6 como mínimo](https://support.google.com/youtube/answer/2853702). Con un solo video para las
  dos, manda la más chica.
- **A comprobar:** contra qué servidor medir. Twitch tiene un modo de prueba sin salir en vivo, pero no se encontró en su
  documentación oficial.

### Para avisar de la placa al límite

- El Administrador de tareas muestra [cuánto se usa la placa](https://devblogs.microsoft.com/directx/gpus-in-the-task-manager/)
  desde Windows 10. **A comprobar:** cómo leerlo desde Mirilla sin gastar de más.
- Mirilla solo sugiere: los gráficos los baja la persona en el juego.

## Plan por etapas

Las etapas 0 a 6 están hechas y la 0.1.0 es la primera versión publicada. De la 7 falta [esto](docs/etapa-7-checklist.md). Lo que
sigue es el plan como se escribió antes de programar. Es solo para **Windows**. Los detalles de cada cosa están en las secciones de
arriba y en [cambios.md](cambios.md).

**Cada etapa va en una rama aparte de `main`** (`etapa-1-borrar`, `etapa-2-identidad`, y así). `main` no recibe commits
de código directo: la rama se une a `main` cuando la etapa termina y pasa compilación y pruebas.

### Etapa 0: pendientes que bloquean

- **Chat de YouTube:** queda fuera hasta decidir lo del cupo y la verificación de Google.
- **Investigado** (detalle en [docs/etapa-0-investigacion.md](docs/etapa-0-investigacion.md), sin probar en Windows):
  pantalla completa exclusiva: `SHQueryUserNotificationState` y, de respaldo, ventana contra monitor; servidor de subida: el
  de ingesta que ya se usa, según `ingest.twitch.tv/ingests`; uso de la placa: contadores PDH `GPU Engine`; calidad en
  caliente: `CODECAPI_AVEncCommonMeanBitRate` con reconstrucción del codificador como respaldo.
- **A probar en Windows** antes de depender de ellos: pantalla completa exclusiva con juegos reales, PDH en las tres marcas de
  placa, y el cambio de bitrate en NVENC, AMF y Quick Sync.
- **A decidir:** si la subida se mide antes de transmitir o solo en vivo.

### Etapa 1: borrar lo que no se necesita

Antes de renombrar o agregar nada, se borra todo lo decidido como «sacar». Solo se borra. Un commit por recorte, con
compilación y pruebas entre uno y otro, y una rama de respaldo antes de empezar. Primero lo más aislado y al final lo que
toca `src/app.rs` y `src/config.rs`.

Código de Linux (`src/linux/` y sus dependencias), TikTok LIVE, celular como fuente, Kick, Facebook Live y servidor
personalizado, fuentes de navegador, buscador de tipografías, mejora de resolución, desenfoque de movimiento, perfiles,
prender la repetición al abrir, «grabar con los ajustes de la transmisión», la opción de apagar «ocultarse de la captura»
y los idiomas que no son español ni inglés.

**No se borra la librería de WebSocket (`tungstenite`),** pero hoy está compilada sin TLS (solo para `ws://` local): en
la etapa 5 habrá que habilitarle TLS para conectarse por `wss://` al chat de Twitch. Las configuraciones viejas con
campos borrados tienen que seguir cargando (aplica a copias portables o migradas, ya que en la etapa 2 la carpeta de
datos pasa a ser la de Mirilla).

### Etapa 2: identidad

Nombre, ejecutable, `Cargo.toml` (`name` y `description`), instalador (con `UpgradeCode` propio), carpeta de datos
(`%APPDATA%\mirilla` en `src/config.rs`), ícono y colores; quitar «RustKam» de todo; versiones nuevas desde el GitHub de
Mirilla (`src/update.rs`, `release.yml`); chequeo de versión en Windows.

### Etapa 2.5: limpieza y reestructuración

Antes de agregar los dos momentos y la ventanita, se parte `src/app.rs` (más de 5.700 líneas) en módulos más chicos
para que lo nuevo no siga creciendo en un solo archivo, y se quitan restos de Linux (`cfg(not(windows))`, `cfg(unix)`)
que ya no aplican. Sin cambiar comportamiento.

### Etapa 3: los dos momentos y la ventanita

Se adelanta antes que los Ajustes para validar cuanto antes el riesgo técnico principal (foco, ocultarse de la captura y
juegos reales):

1. **Prototipo primero:** foco sin robarlo al juego, ocultarse de la captura y prueba con un juego real.
2. Los estados preparar, grabando, en vivo y pantalla grande durante la sesión.
3. La tirita y sus zonas, los atajos, el aviso si no se puede ocultar y el aviso de pantalla completa exclusiva.

### Etapa 4: ajustes y pantalla grande

Las seis páginas de [Los ajustes](#los-ajustes), con el codificador igual en Transmisión y Grabación.

### Etapa 5: chat y alertas de Twitch

Login de app pública (flujo PKCE o Device Code, renovación de tokens vencidos), conexión `wss://` a EventSub con
reconexión y keepalive (`session_reconnect`), chat con campanita y las cuatro alertas dibujadas por Mirilla. YouTube,
después.

### Etapa 6: rendimiento

Calidad recomendada, calidad que se adapta (con respaldo si el driver de la placa ignora cambios de bitrate en caliente,
y opción para desactivarla si no se quiere bajar la calidad de la grabación local), medida de la subida, aviso de placa
al límite y de codificación por procesador, prioridad al grabar. Se miden los fps del juego con y sin Mirilla antes y
después de cada punto.

### Etapa 7: antes de publicar

Probar con juegos y anti-trampas en Windows 10 2004 y Windows 11; firmar el ejecutable y el instalador; actualizar el
CHANGELOG, el README y la maqueta.

**Riesgos:** ocultar la ventanita de la captura y los anti-trampas; `src/app.rs` y `src/config.rs` son enormes; el cambio
de bitrate en caliente depende del driver de cada placa; nada de rendimiento está medido.

## Límites conocidos

- [Ocultar una ventana de la captura](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowdisplayaffinity)
  funciona desde Windows 10 versión 2004, y por eso ese es el mínimo. En uno anterior saldría un recuadro
  sin contenido en su lugar. Microsoft no lo garantiza como protección.
- Si Windows no logra ocultar la ventana principal, hoy el programa no avisa. Mirilla
  [va a hacerlo](#si-windows-no-logra-ocultarla). El código heredado ya lo comprueba en sus avisos chicos (`src/win/sys.rs`).
- El instalador y el programa todavía no revisan la versión de Windows.
- Hoy se puede ocultar la ventana principal, solo mientras se graba o se transmite. Esa ventana mide
  como mínimo 900×620, demasiado para flotar sobre un juego.
