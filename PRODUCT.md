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

## Identidad

- **Ícono:** [un ojo con la pupila roja de REC](docs/images/mirilla-icono.svg).
- **Colores:** verde azulado oscuro `#0f3b40`, amarillo `#ffd35c` y rojo `#e5484d` para lo que se graba o está en vivo.
- **Nombres:** el ejecutable, el instalador y la carpeta de datos se llaman Mirilla, separados de los de RustKam.

Por ahora el ícono y los colores están en la maqueta y el README. El programa sigue con los de RustKam, y con
sus nombres.

## El chat

Es solo para leer. Se puede colapsar, y en ese caso una campanita sin sonido muestra cuántos mensajes nuevos
entraron y se mueve con cada uno.

### Cómo se conecta

**Decidido:** el chat arranca por Twitch y el de YouTube se suma después. Transmitir a YouTube no cambia.

El motivo es que Mirilla es para que la baje cualquiera, y el cupo de YouTube es para todo el programa.

**Recomendación para YouTube, por definir:** sumarlo por la vía oficial y con la cuenta de cada
usuario, y no ofrecerlo a todos hasta que Google dé más cupo. Si no lo da, queda mostrar la página de chat
del propio YouTube, sin contador.

Lo que sigue se leyó en la documentación oficial el 24/12/2026. No se probó nada.

| | Twitch | YouTube |
| --- | --- | --- |
| Quién inicia sesión | El usuario, con el permiso `user:read:chat` | Un chat público se lee [con una clave o con la cuenta](https://developers.google.com/youtube/v3/live/docs/liveChatMessages/streamList); uno privado o para miembros, solo con la cuenta |
| Cómo llegan los mensajes | Por una [conexión que queda abierta](https://dev.twitch.tv/docs/eventsub/handling-websocket-events/) | Por una conexión que YouTube cierra a los 10 segundos, más o menos, y hay que reabrir |
| Límite | [Por usuario](https://dev.twitch.tv/docs/eventsub/manage-subscriptions/): que la use más gente no lo gasta | [10.000 unidades por día](https://developers.google.com/youtube/v3/determine_quota_cost) para todo el programa, a 5 por pedido |
| Clave secreta | [No hace falta](https://dev.twitch.tv/docs/authentication/getting-tokens-oauth/) en un programa registrado como público | Google avisa que un programa de escritorio [no puede guardar secretos](https://developers.google.com/youtube/data/live/guides/auth/installed-apps) |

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
- Una **fuente** es cada cosa que se muestra: pantalla, ventana o juego, cámara, imagen, texto, y alerta o página web.
  Puede haber varias a la vez, y la de más arriba en la lista tapa a las de abajo.
- Las escenas y las fuentes se agregan con un + en la pantalla grande. Ahí también se quitan, se renombran las escenas
  y se ordenan las fuentes.

El código heredado ya permite agregar, quitar y ordenar las dos cosas (`src/app/scene_ui.rs`).

## Los ajustes

Se abren con el engranaje de la pantalla grande. En la ventanita no están: se entra agrandando.

**Decidido:** lo de todos los días a la vista, con el codificador incluido, y lo técnico plegado en «Avanzado», como en
la maqueta.

| Página | A la vista | Avanzado |
| --- | --- | --- |
| General | Idioma, bandeja, notificaciones, preguntar antes de empezar o terminar, grabar también al transmitir, seguir grabando al cortar | – |
| Transmisión | Twitch y YouTube con su clave, codificador, reconexión | Bitrate de video y de audio, control de tasa, keyframes, retraso |
| Grabación | Codificador, carpeta, calidad, formato, repetición instantánea | Códec, placa de video, bitrate propio, nombre del archivo, dividir el archivo |
| Audio | Audio de la PC, micrófono, quitar el ruido | Por dónde escucharse, varias pistas, filtros de cada canal |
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
- **Audio de un solo programa:** se suma con el + de Audio en la pantalla grande, hasta 8, cada uno con su volumen.
- **Filtros de audio por canal:** mezclar a mono, puerta de ruido, compresor, bajar el canal al hablar, desfase,
  escucharlo y pistas. Quitar el ruido sigue siendo solo del micrófono.
- **Transición entre escenas:** corte, o fundido de 150, 250, 500 o 1000 ms. Se usa también al cambiar en vivo.

### Lo que se saca, y qué se pierde

- **Perfiles:** ya no se pueden guardar varias configuraciones ni importarlas o exportarlas. Queda una sola.
- **Prender la repetición al abrir:** hay que prenderla a mano o con su atajo cada vez que se abre el programa.
- **Grabar con los ajustes de la transmisión:** viene apagado. Servía para empezar a transmitir con una grabación en
  curso sin reiniciarla. Sin eso, si la grabación no sirve para transmitir (otro códec, bitrate más alto que el de la
  transmisión, bitrate variable o keyframes a más de 4 segundos), el programa pregunta y, si se acepta, guarda la
  grabación y la sigue en un archivo nuevo (`start_streaming`, `stream_conflict` y `restart_for_stream` en
  `src/app.rs`). Si sirve, no se corta. Empezando por la transmisión tampoco: las dos usan el mismo video.
  **Decidido:** queda así.

**Por definir:** qué hacer con ocultar el programa de la captura y con buscar versiones nuevas.

## La tirita

La ventanita es una tirita de una sola línea que abre lo que se le pide, y nada más. Así tapa lo menos posible.

| Zona | Qué muestra | Qué abre |
| --- | --- | --- |
| Izquierda | El punto rojo y el tiempo | Los controles: terminar, pausar, micrófono, foto, escena y agrandar |
| Derecha | La campanita y los mensajes nuevos | El chat |

- Tocar una zona abre su parte, y tocarla de nuevo la cierra. Pueden estar las dos abiertas, pero un toque nunca
  abre las dos.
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
| Con el chat | 5,5 % | – |
| Con las dos partes | 8,4 % | – |

## La ventanita sobre el juego

**Decidido:**

- Mirilla recomienda jugar en «ventana sin bordes» y avisa si la ventanita no se puede ver.
- Tocarla no saca al juego de foco, y todos sus controles tienen un atajo de teclado.
- Antes de publicarla se prueba con juegos que tengan anti-trampas.

Leído el 24/12/2026. No se probó con ningún juego.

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

**Decidido:** el público nunca tiene que ver la ventanita, así que si no se puede ocultar, no aparece.

- **Antes de achicarse:** Mirilla comprueba que Windows la oculta. Si no, avisa antes de empezar, y todo se maneja con
  los atajos de teclado.
- **Ya en vivo:** si deja de estar oculta, se esconde enseguida.
- **La pantalla grande:** el mismo cuidado. En vivo tampoco debe salir.

**Por definir:** las teclas. Hoy terminar la transmisión y silenciar el micrófono no tienen ninguna de fábrica, y sin la
ventanita harían falta.

### Los atajos de teclado

El programa ya tiene atajos que andan con el juego adelante, y se cambian en Ajustes.

| Control de la ventanita | Hoy |
| --- | --- |
| Terminar la grabación | Está: `Ctrl+Alt+R`, el mismo que empieza |
| Terminar la transmisión | Está, sin tecla asignada |
| Pausar | Está: `Ctrl+Alt+P` |
| Silenciar el micrófono | Está, sin tecla asignada |
| Sacar una foto | Está, sin tecla asignada |
| Cambiar de escena | Está para las primeras seis, sin tecla asignada |
| Agrandar y volver a la ventanita | Falta |
| Abrir y colapsar el chat | Falta |
| Abrir y colapsar los controles | Falta |

También hay para pulsar para hablar y la repetición instantánea. **Por definir:** las teclas de
cada uno.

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
- Nadie puede asegurar que no pase nada. Ayuda no tocar el juego ni leer su memoria, firmar el programa, probar primero
  con los juegos más usados y avisarle al usuario.

## Rendimiento

**Decidido:**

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
- **Prioridad:** no se encontró que el código pida prioridad para sus hilos ni para la placa.
- **Desenfoque de movimiento:** viene apagado (`MotionBlur` en `src/scene.rs`), así que sacarlo ahorra solo a quien lo
  prendería. El dibujo está en `src/win/compositor.rs`.
- **Lo que ya está bien:** transmitir y grabar a la vez usan un solo codificador (`src/app.rs`).

## Etapas propuestas

1. **Identidad** propia en el programa.
2. **Simplificar:** sacar lo que no va.
3. **La ventanita.**

El programa todavía no empezó a cambiar.

## Límites conocidos

- [Ocultar una ventana de la captura](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowdisplayaffinity)
  funciona desde Windows 10 versión 2004, y por eso ese es el mínimo. En uno anterior saldría un recuadro
  sin contenido en su lugar. Microsoft no lo garantiza como protección.
- Si Windows no logra ocultar la ventana principal, hoy el programa no avisa. Mirilla
  [va a hacerlo](#si-windows-no-logra-ocultarla), como ya hace el código heredado con sus avisos chicos (`src/win/sys.rs`).
- El instalador y el programa todavía no revisan la versión de Windows.
- Hoy se puede ocultar la ventana principal, solo mientras se graba o se transmite. Esa ventana mide
  como mínimo 900×620, demasiado para flotar sobre un juego.
