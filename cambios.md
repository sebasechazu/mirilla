# Cambios, mejoras e ideas

Bandeja de entrada con lo que **todavía está pendiente o por definir** en Mirilla. Cuando algo se resuelve, se saca de acá y queda reflejado en [PRODUCT.md](PRODUCT.md), [DESIGN.md](DESIGN.md) o [CHANGELOG.md](CHANGELOG.md).

Estados: **decidido** y **por definir**.

## Cambios

| Fecha | Qué | Estado |
| --- | --- | --- |
| 25/12/2026 | Probar las cuatro alertas de Twitch con una cuenta real. Queda para más adelante | Decidido |
| 26/12/2026 | Mandar la transmisión a Twitch cifrada (RTMPS). Hoy la clave viaja sin cifrar. El programa ya soporta RTMPS: Twitch usa `rtmp://` por la dirección de fábrica (`default_server` en `src/config.rs`). También pasa a RTMPS quien tiene guardada la dirección de fábrica. Probarlo transmitiendo antes de unir a `main` | Decidido |
| 26/12/2026 | Probar en Windows lo que trajo la 0.1.3: las correcciones de la revisión, la pantalla grande nueva y el control local. Las grabaciones, la transmisión a Twitch y las dos a la vez ya se probaron y andan bien. Por ahora se prueba todo en Twitch: el chat de YouTube espera a que la transmisión a YouTube esté configurada. Falta precisar qué queda sin probar: el control local quizás ya esté cubierto en parte, porque el Stream Deck se probó con uno real | Decidido |
| 27/12/2026 | Ver que el título quede también en el video guardado de Twitch. Ponerlo desde Mirilla ya se probó y anda bien | Decidido |
| 29/12/2026 | Mirar en un video guardado de Twitch que la música marcada «Sin VOD» no haya quedado. La tarjeta de Audio nueva ya se probó y anda bien | Decidido |
| 26/12/2026 | Cambiar el título también en YouTube, con el mismo campo que Twitch: uno para los dos. Pide un permiso de Google más amplio que el de hoy (`youtube.readonly`), así que hay que volver a conectar la cuenta. Para probarlo hace falta tener la transmisión a YouTube configurada | Decidido |
| 30/12/2026 | Que cada audio que se agregue ya venga con «Bajar cuando hablo» prendido, y que cada uno lo pueda cambiar o apagar. [Detalle](#el-volumen-que-baja-al-hablar) | Decidido |
| 30/12/2026 | Cinco escenas que ya vienen con su imagen: Empezamos pronto, Juego, Solo charlando, Ahora vuelvo y Terminamos. [Detalle](#las-cinco-escenas) | Decidido |
| 30/12/2026 | Cambiar la estética y la imagen de marca de Mirilla a algo retro gamer de 32 bits: ícono nuevo, sin el ojo, y otros colores. Reemplaza lo elegido el 24/12/2026. [Detalle](#la-estética-nueva) | Decidido |
| 30/12/2026 | La mascota de Mirilla: Bolita, un robotito pixelado con cabeza de cámara. [Detalle](#la-estética-nueva) | Decidido |
| 30/12/2026 | Los colores de la estética nueva: violeta, fucsia y celeste, los del boceto de Bolita. También en las cinco escenas | Decidido |
| 30/12/2026 | Poder cambiar los colores de la aplicación: de fábrica, los de Bolita, y cuatro temas más: Arcade, Portátil, Atardecer y Consola clara. [Detalle](#los-temas-de-color) | Decidido |
| 30/12/2026 | Las imágenes de las cinco escenas: las de Bolita, ya terminadas. En Juego se asoma apenas detrás de la cámara, para que se vea limpio | Decidido |
| 30/12/2026 | Poder elegir 1440p a 60 fps en la pantalla grande, solo para grabar y sin cambiar la calidad del vivo. [Detalle](#grabar-en-2k) | Decidido |
| 30/12/2026 | Programar todo lo decidido de una sola tirada y sacarlo como la 0.2.0 | Decidido |

## Mejoras

| Fecha | Qué | Estado |
| --- | --- | --- |
| 24/12/2026 | La PC de medida: 8 GB de memoria, sin placa de video aparte, transmitiendo en 720p a 30 fps. Es una meta para probar, todavía sin medir | Decidido |
| 24/12/2026 | Prioridad al grabar, para perder menos cuadros con la placa al máximo. La opción ya está programada y viene apagada (Ajustes, «Prioridad alta al grabar o transmitir»). Puede sacarle fps al juego: falta medirlo antes de dejarlo de fábrica. [PRODUCT.md](PRODUCT.md) todavía dice que el código no la pide | Decidido |
| 24/12/2026 | Medir los fps del juego con y sin Mirilla | Decidido |

## Ideas

| Fecha | Qué | Estado |
| --- | --- | --- |
| 26/12/2026 | El plugin de Stream Deck (`streamdeck-plugin/`) no se publica en la tienda de Elgato: quien lo quiera lo baja del repositorio. Ya se probó con un Stream Deck real | Decidido |

## Detalle de lo pedido el 30/12/2026

Mirado en el código de la 0.1.5, sin programar nada. Las siete propuestas quedaron aprobadas el 30/12/2026.

### La estética nueva

- **Decidido:** retro gamer de 32 bits, sin el ojo y con otros colores.
- **La mascota, decidida:** Bolita, un robotito pixelado, redondo, con cabeza de cámara y la tapa del lente de boina. Se eligió
  entre tres bocetos.
- **El ícono:** la cara de Bolita, con la luz roja prendida al grabar o transmitir y apagada el resto del tiempo.
- **La letra, decidida:** los títulos en píxeles, con Jersey 15 (licencia OFL, 16 KB). Todo lo demás sigue en
  Segoe UI. Hoy el programa no incluye ninguna letra: habría que sumarla, con su licencia.
- **Los colores, decididos:** violeta, fucsia y celeste, como en el boceto de Bolita. Los tonos exactos
  están en la maqueta.
- **Qué alcanza:** el ícono del programa y de la bandeja, los colores y botones (`src/app/theme.rs`, `src/app/icons.rs`), el
  instalador, el plugin de Stream Deck, el sitio, la maqueta, las capturas, el README y [DESIGN.md](DESIGN.md).
- **Ya está en la maqueta.** El programa, el sitio, el README y DESIGN.md cambian cuando se programe.

### Los temas de color

- **Decidido:** cinco temas, que se eligen en Ajustes › General y se ven al instante.

| Tema | Cómo es | Fondo | Lo elegido | Adorno |
| --- | --- | --- | --- | --- |
| Bolita, el de fábrica | Violeta, celeste y fucsia | `#140D33` | `#7BE3F8` | `#E8359A` |
| Arcade | Negro, verde lima y naranja | `#060705` | `#B6F23A` | `#FF8C1A` |
| Portátil | Verdes suaves, como una pantallita vieja | `#14231A` | `#B9DFA0` | `#4F8A5B` |
| Atardecer | Azul noche, naranja y rosa | `#101535` | `#FFB066` | `#FF6FA5` |
| Consola clara | Gris claro, violeta y rojo oscuro | `#E4E4EA` | `#5A3DB0` | `#A3384A` |

- **El rojo de «en vivo»:** `#D9142F`, el mismo en los cinco, solo para transmitir, grabar y terminar. El punto rojo lleva un borde del color
  del texto, para que se note sobre cualquier fondo.
- **Contraste, calculado:** en los cinco, todo texto llega a 4,5 a 1 o más contra su fondo. En Portátil, el texto de error
  sobre un renglón elegido o resaltado quedaría en 4,06 a 1: falta ver si llega a aparecer ahí.
- **La paleta completa** de cada uno, 34 colores, está al principio de `docs/maqueta.html`.
- **Hoy:** hay un solo juego de 35 colores, fijo al compilar (`src/app/theme.rs`). Las pantallas los usan por su nombre en unos
  260 lugares, casi todos en `src/app`, así que no hay que rehacerlas.
- **Qué haría falta:**
  - Juntar los 35 colores en una paleta por tema, y que cada pantalla lea la del tema elegido en lugar de un valor fijo.
  - Guardar el tema en los ajustes. Quien actualiza sin haber elegido recibe el de fábrica.
  - Volver a aplicar los colores al cambiarlo. Hoy `apply_theme` corre una sola vez, al abrir, y también carga las letras: hay
    que separar las dos cosas.
  - Avisarle a la ventanita que se redibuje, porque lo hace solo si cambia algo.
  - Pasar a la paleta los colores sueltos: el fondo detrás de los Ajustes (`src/app/settings_ui.rs`).
  - Consola clara es un tema claro, y hoy el programa fuerza el oscuro de `egui`: hay que revisar también sombras y foco.
- **Se puede sin reiniciar:** sí, por lo que se lee en el código. Falta comprobarlo al programarlo. No hace falta redibujar más
  que al cambiar de tema, así que no debería gastar más.
- **Lo que no cambia con el tema:** el rojo de en vivo, el ícono, Bolita y el plugin de Stream Deck. Los errores, los avisos y los
  nombres de Twitch y YouTube solo se oscurecen en Consola clara, para que se lean.
- **Las cinco escenas:** usan los colores de fábrica. No cambian al elegir otro tema.
- **Las alertas y el chat en pantalla, decidido:** no siguen al tema, usan siempre los colores de Bolita, como las escenas. En
  el programa sus colores están aparte (`src/overlay.rs`).
- **Para probar:** que en cada tema se lea bien el texto, y que las capturas de prueba salgan en todos.

### El volumen que baja al hablar

- **Hoy:** ya existe, en los filtros de cada audio, y viene apagado (`DuckingConfig` en `src/dsp.rs`). Cuando el micrófono
  pasa los -32 dB, baja ese audio 10 dB en 20 ms, y lo vuelve a subir 250 ms después de que se calla.
- **Decidido:** prendido en cada programa o juego que se agregue, con esos mismos números y todo editable. Se cambia en
  `add_app_audio` (`src/config.rs`).
- **Sistema, decidido:** prendido también, pero solo en una instalación nueva.
- **Lo ya configurado, decidido:** no tocarlo. Quien actualiza conserva sus audios como los tiene. Por eso el valor
  de fábrica va en los audios nuevos y no en `DuckingConfig::default`, que también completa los ajustes viejos.
- **A tener en cuenta:** con parlantes, el juego puede entrar por el micrófono y bajarse solo. Y al grabar varias pistas,
  la bajada queda también en la pista de cada audio.

### Las cinco escenas

- **Hoy:** el + de Escenas ofrece una vacía y cuatro modelos sin imagen (`Preset` en `src/scene.rs`). «Terminamos» no está.
- **Decidido:** Empezamos pronto, Juego, Solo charlando, Ahora vuelvo y Terminamos, cada una con su imagen.

| Escena | De atrás para adelante | La imagen |
| --- | --- | --- |
| Empezamos pronto | Imagen, texto | Fondo completo |
| Juego | Juego, cámara, imagen | Marco transparente, con el hueco de la cámara abajo a la derecha |
| Solo charlando | Imagen, cámara, chat, texto | Fondo con un lugar para la cámara y otro para el chat |
| Ahora vuelvo | Imagen, texto | Fondo completo |
| Terminamos | Imagen, texto | Fondo completo |

- **Los colores y el orden, decididos:** los colores de fábrica de la estética nueva, con las fuentes ya acomodadas.
- **Las imágenes, decididas:** Bolita saluda con una claqueta en Empezamos pronto, se asoma detrás de la cámara en Juego, charla
  con un vaso en la mano en Solo charlando, sale corriendo en Ahora vuelvo y se duerme en Terminamos.
- **Medidas:** PNG de 2560×1440, y transparente la de Juego, que va arriba del juego y de la cámara. En las demás, las fuentes van
  arriba de la imagen.

| Lugar | En 2560×1440: desde, y medida | En 1920×1080: desde, y medida |
| --- | --- | --- |
| Juego, la cámara | (1840, 1016), 640×360 | (1380, 762), 480×270 |
| Solo charlando, la cámara | (96, 96), 1408×792 | (72, 72), 1056×594 |
| Solo charlando, el chat | (1632, 96), 832×1248 | (1224, 72), 624×936 |

- **El dibujo es de 320×180 puntos** agrandado ocho veces: guardado así pesa mucho menos y no pierde nada. En la maqueta, las
  cinco juntas pesan 51 KB.
- **Falta:** en el repo (`docs/images/escenas/`) están a 1280×720. Hay que generarlas a 2560×1440.
- **El texto, decidido:** que no esté dibujado en la imagen y sea una fuente de Texto. Así cada uno escribe lo suyo
  y sale en español o en inglés.
- **Dónde se guardan, decidido:** adentro de `mirilla.exe`, porque también se usa suelto, y copiarlas a la carpeta de datos al
  agregar la escena. La fuente Imagen lee un archivo por su ruta.
- **Cuándo aparecen, decidido:** en una instalación nueva ya están las cinco. Quien ya tiene escenas las agrega con el +.
- **El lienzo vertical, decidido:** por ahora la imagen va entera y centrada, en una franja, sobre fondo violeta. En Juego no
  se usa el marco, porque la cámara queda en otro lugar. Las imágenes verticales se pueden dibujar más adelante.

### Grabar en 2K

- **Hoy:** se puede en Ajustes › Video, con 1440p y 60. La lista Calidad de la pantalla grande no lo ofrece (`COMMON` en
  `src/app/main_ui.rs`). La resolución y los fps son los mismos para grabar y para transmitir.
- **Decidido:** 1440p a 60 a la vista en la pantalla grande, solo para grabar. El vivo no cambia de calidad.
- **La opción, decidida:** una opción más en la lista Calidad, «1440p a 60 fps, solo para grabar». Si se transmite con esa opción
  elegida, el vivo sale con la última calidad que se usó para transmitir.
- **Al transmitir y grabar a la vez:** el video se arma una sola vez, así que la grabación sale con la calidad del vivo. Hacer
  las dos distintas pide armar dos videos, y eso va contra las PC modestas.
- **Si ya se está grabando en 2K y se empieza a transmitir:** tiene que cortar en otro archivo, como hoy cuando los
  ajustes no sirven. Esa revisión (`stream_conflict` en `src/app.rs`) no mira la resolución: hay que sumarla, antes de la
  salida temprana para las grabaciones que ya usan los ajustes de transmisión.
- **Para que sea 2K de verdad:** la pantalla o el juego tienen que estar en 2560×1440. Si son más chicos, 1440p no los
  agranda. Con la resolución Nativa, una pantalla de 2K ya se graba en 2K.
- **Tamaño del archivo:** calculado con las calidades de hoy, unos 10 GB por hora en Alta, la de fábrica, y 19 GB en Máxima.
- **Falta probar:** que una placa integrada llegue a 1440p a 60 sin perder cuadros.
