# Cambios, mejoras e ideas

Bandeja de entrada con lo que **todavía está pendiente o por definir** en Mirilla. Cuando algo se resuelve, se saca de acá y queda reflejado en [PRODUCT.md](PRODUCT.md), [DESIGN.md](DESIGN.md) o [CHANGELOG.md](CHANGELOG.md).

Estados: **decidido** y **por definir**.

## Cambios

| Fecha | Qué | Estado |
| --- | --- | --- |
| 25/12/2026 | Probar las cuatro alertas de Twitch con una cuenta real. Queda para más adelante | Decidido |
| 26/12/2026 | Mandar la transmisión a Twitch cifrada (RTMPS). Hoy la clave viaja sin cifrar. Hay que probarlo con una cuenta antes de cambiarlo | Por definir |
| 26/12/2026 | Probar en Windows lo que trajo la 0.1.3: las correcciones de la revisión, la pantalla grande nueva y el control local. Las grabaciones, la transmisión a Twitch y las dos a la vez ya se probaron y andan bien. Por ahora se prueba todo en Twitch: el chat de YouTube espera a que la transmisión a YouTube esté configurada | Decidido |
| 27/12/2026 | Ver que el título quede también en el video guardado de Twitch. Ponerlo desde Mirilla ya se probó y anda bien | Decidido |
| 29/12/2026 | Mirar en un video guardado de Twitch que la música marcada «Sin VOD» no haya quedado. La tarjeta de Audio nueva ya se probó y anda bien | Decidido |
| 26/12/2026 | Cambiar el título también en YouTube, cuando la transmisión a YouTube esté configurada | Por definir |
| 30/12/2026 | Que cada audio que se agregue ya venga con «Bajar cuando hablo» prendido, y que cada uno lo pueda cambiar o apagar. [Detalle](#el-volumen-que-baja-al-hablar) | Decidido |
| 30/12/2026 | Cinco escenas que ya vienen con su imagen: Empezamos pronto, Juego, Solo charlando, Ahora vuelvo y Terminamos. [Detalle](#las-cinco-escenas) | Decidido |
| 30/12/2026 | Cambiar la estética y la imagen de marca de Mirilla a algo retro gamer de 32 bits: ícono nuevo, sin el ojo, y otros colores. Reemplaza lo elegido el 24/12/2026. [Detalle](#la-estética-nueva) | Decidido |
| 30/12/2026 | La mascota de Mirilla: Bolita, un robotito pixelado con cabeza de cámara. [Detalle](#la-estética-nueva) | Decidido |
| 30/12/2026 | Los colores de la estética nueva: violeta, fucsia y celeste, los del boceto de Bolita. También en las cinco escenas | Decidido |
| 30/12/2026 | Poder cambiar los colores de la aplicación: de fábrica, los de la estética nueva, y 3 o 4 combinaciones más para elegir. [Detalle](#los-temas-de-color) | Decidido |
| 30/12/2026 | Cuáles son esas 3 o 4 combinaciones | Por definir |
| 30/12/2026 | Las imágenes de las cinco escenas. Las primeras muestras quedaron descartadas; se rehacen con la estética nueva, acá o afuera | Por definir |
| 30/12/2026 | Poder elegir 1440p a 60 fps en la pantalla grande, solo para grabar y sin cambiar la calidad del vivo. [Detalle](#grabar-en-2k) | Decidido |

## Mejoras

| Fecha | Qué | Estado |
| --- | --- | --- |
| 24/12/2026 | La PC de medida: 8 GB de memoria, sin placa de video aparte, transmitiendo en 720p a 30 fps. Es una meta para probar, todavía sin medir | Decidido |
| 24/12/2026 | Prioridad al grabar, para perder menos cuadros con la placa al máximo. Puede sacarle fps al juego: hay que medirlo antes de dejarlo de fábrica | Decidido |
| 24/12/2026 | Medir los fps del juego con y sin Mirilla | Decidido |

## Ideas

| Fecha | Qué | Estado |
| --- | --- | --- |
| 26/12/2026 | Publicar el plugin de Stream Deck (`streamdeck-plugin/`) en la tienda de Elgato. Ya se probó con un Stream Deck real | Por definir |

## Detalle de lo pedido el 30/12/2026

Mirado en el código de la 0.1.5, sin programar nada. Lo que dice **propuesta** falta que lo apruebe Sebas.

### La estética nueva

- **Decidido:** retro gamer de 32 bits, sin el ojo y con otros colores.
- **La mascota, decidida:** Bolita, un robotito pixelado, redondo, con cabeza de cámara y la tapa del lente de boina. Se eligió
  entre tres bocetos.
- **Propuesta:** que su luz roja se prenda al grabar, que tenga una pose para cada una de las cinco escenas y que su cara sea el
  ícono de Mirilla.
- **Los colores, decididos:** violeta, fucsia y celeste, como en el boceto de Bolita. Los tonos exactos salen del diseño final.
- **Qué alcanza:** el ícono del programa y de la bandeja, los colores y botones (`src/app/theme.rs`, `src/app/icons.rs`), el
  instalador, el plugin de Stream Deck, el sitio, la maqueta, las capturas, el README y [DESIGN.md](DESIGN.md).
- **Hasta que se elija:** todo eso queda como está.

### Los temas de color

- **Decidido:** la aplicación viene con los colores de la estética nueva y ofrece 3 o 4 combinaciones más para quien quiera
  cambiarla.
- **Por definir:** cuáles son.
- **Hoy:** hay un solo juego de 35 colores, fijo al compilar (`src/app/theme.rs`). Las pantallas los usan por su nombre en unos
  260 lugares, casi todos en `src/app`, así que no hay que rehacerlas.
- **Qué haría falta:**
  - Juntar los 35 colores en una paleta por tema, y que cada pantalla lea la del tema elegido en lugar de un valor fijo.
  - Guardar el tema en los ajustes. Quien actualiza sin haber elegido recibe el de fábrica.
  - Volver a aplicar los colores al cambiarlo. Hoy `apply_theme` corre una sola vez, al abrir, y también carga las letras: hay
    que separar las dos cosas.
  - Avisarle a la ventanita que se redibuje, porque lo hace solo si cambia algo.
  - Pasar a la paleta los colores sueltos: el fondo detrás de los Ajustes (`src/app/settings_ui.rs`).
- **Se puede sin reiniciar:** sí, por lo que se lee en el código. Falta comprobarlo al programarlo. No hace falta redibujar más
  que al cambiar de tema, así que no debería gastar más.
- **Propuesta para elegirlo:** una lista «Colores» en Ajustes › General, con una muestra de cada uno y el cambio a la vista.
- **Propuesta para lo que no cambia:** el rojo de en vivo, los errores y los colores de Twitch y YouTube quedan iguales en todos,
  porque significan algo. El ícono, Bolita y el plugin de Stream Deck tampoco cambian: son imágenes.
- **Las cinco escenas:** usan los colores de fábrica. **Propuesta:** que no cambien al elegir otro tema, porque son imágenes.
- **Por definir:** si las alertas y el chat en pantalla siguen al tema. Los ve el público, y sus colores están aparte
  (`src/overlay.rs`).
- **Para probar:** que en cada tema se lea bien el texto, y que las capturas de prueba salgan en todos.

### El volumen que baja al hablar

- **Hoy:** ya existe, en los filtros de cada audio, y viene apagado (`DuckingConfig` en `src/dsp.rs`). Cuando el micrófono
  pasa los -32 dB, baja ese audio 10 dB en 20 ms, y lo vuelve a subir 250 ms después de que se calla.
- **Decidido:** prendido en cada programa o juego que se agregue, con esos mismos números y todo editable. Se cambia en
  `add_app_audio` (`src/config.rs`).
- **Propuesta para Sistema:** prendido también, pero solo en una instalación nueva.
- **Propuesta para lo ya configurado:** no tocarlo. Quien actualiza conserva sus audios como los tiene. Por eso el valor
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
- **Las imágenes:** las primeras muestras, con el ojo y los colores de hoy, quedaron descartadas. Se hacen de nuevo con [la
  estética nueva](#la-estética-nueva).
- **Medidas:** PNG de 2560×1440, y transparente la de Juego. Los lugares de la cámara y del chat, de 16:9 la cámara, se fijan con
  el diseño nuevo.
- **Propuesta para el texto:** que no esté dibujado en la imagen y sea una fuente de Texto. Así cada uno escribe lo suyo
  y sale en español o en inglés.
- **Propuesta para guardarlas:** adentro de `mirilla.exe`, porque también se usa suelto, y copiarlas a la carpeta de datos al
  agregar la escena. La fuente Imagen lee un archivo por su ruta.
- **Propuesta para cuándo aparecen:** en una instalación nueva ya están las cinco. Quien ya tiene escenas las agrega con el +.
- **Por definir:** qué hacer con el lienzo vertical, donde una imagen de 16:9 no entra.

### Grabar en 2K

- **Hoy:** se puede en Ajustes › Video, con 1440p y 60. La lista Calidad de la pantalla grande no lo ofrece (`COMMON` en
  `src/app/main_ui.rs`). La resolución y los fps son los mismos para grabar y para transmitir.
- **Decidido:** 1440p a 60 a la vista en la pantalla grande, solo para grabar. El vivo no cambia de calidad.
- **Propuesta:** una opción más en la lista Calidad, «1440p a 60 fps, solo para grabar». Si se transmite con esa opción
  elegida, el vivo sale con la última calidad que se usó para transmitir.
- **Al transmitir y grabar a la vez:** el video se arma una sola vez, así que la grabación sale con la calidad del vivo. Hacer
  las dos distintas pide armar dos videos, y eso va contra las PC modestas.
- **Si ya se está grabando en 2K y se empieza a transmitir:** tiene que cortar en otro archivo, como hoy cuando los
  ajustes no sirven. Esa revisión (`stream_conflict` en `src/app.rs`) no mira la resolución: hay que sumarla.
- **Para que sea 2K de verdad:** la pantalla o el juego tienen que estar en 2560×1440. Si son más chicos, 1440p no los
  agranda. Con la resolución Nativa, una pantalla de 2K ya se graba en 2K.
- **Tamaño del archivo:** calculado con las calidades de hoy, unos 10 GB por hora en Alta, la de fábrica, y 19 GB en Máxima.
- **Falta probar:** que una placa integrada llegue a 1440p a 60 sin perder cuadros.
