# Cambios, mejoras e ideas

Bandeja de entrada con lo que **todavía está pendiente o por definir** en Mirilla. Cuando algo se resuelve, se saca de acá y queda reflejado en [PRODUCT.md](PRODUCT.md), [DESIGN.md](DESIGN.md) o [CHANGELOG.md](CHANGELOG.md).

Estados: **decidido** y **por definir**.

## Cambios

| Fecha | Qué | Estado |
| --- | --- | --- |
| 24/12/2026 | Antes de publicar, probar la ventanita con juegos que tengan anti-trampas (Vanguard ya se probó con Valorant; faltan otras familias) | Decidido |
| 24/12/2026 | Más adelante, cómo se suma el chat de YouTube ([la recomendación](PRODUCT.md#cómo-se-conecta)) | Por definir |
| 25/12/2026 | Probar en Windows lo que no se ve en las imágenes: la forma de la ventanita, arrastrarla y que el público no la vea | Por definir |
| 25/12/2026 | Probar las cuatro alertas de Twitch con una cuenta real | Por definir |
| 26/12/2026 | Repasar los Ajustes y el menú «⋯», y dejar solo lo que se usa («Abrir la carpeta de grabaciones» se queda). Pendiente sacar las opciones repetidas («Grabar también al transmitir» de Ajustes y «Vista previa» del menú «⋯» y clic derecho) después de unir `revision` | Decidido |
| 26/12/2026 | Mandar la transmisión a Twitch cifrada (RTMPS). Hoy la clave viaja sin cifrar. Hay que probarlo con una cuenta antes de cambiarlo | Por definir |
| 26/12/2026 | Revisión de código y lotes 0–7 de correcciones/limpieza en `origin/revision` (`e1e70dc`): falta revisar y unir a `main` | Decidido |
| 26/12/2026 | Unificar alertas, avisos y errores en una píldora del header con desplegable flotante (en lugar de apilar `warnings()` y mezclar `status` debajo de la vista previa en `src/app/main_ui.rs`), para no romper ni empujar contenedores. Prototipado en `docs/maqueta.html`; implementar en Rust después de unir `revision` | Decidido |
| 26/12/2026 | Ventanita: cuando llega un mensaje nuevo con el chat cerrado, en lugar de abrir el chat ancho (`420px`), mostrar un aviso compacto de 1 línea (`270×36px`) durante `4 s` con pausa mínima de `8 s` antes de volver a asomar (el clic abre el chat completo; mientras tanto la campanita suma el contador). Los controles ya se cierran solos a los 5 s (`IDLE = 5.0` en `src/app/overlay_ui.rs`). Prototipado en `docs/maqueta.html`; falta pasarlo a Rust después de unir `revision` | Decidido |

## Mejoras

| Fecha | Qué | Estado |
| --- | --- | --- |
| 24/12/2026 | La PC de medida: 8 GB de memoria, sin placa de video aparte, transmitiendo en 720p a 30 fps. Es una meta para probar, todavía sin medir | Decidido |
| 24/12/2026 | Prioridad al grabar, para perder menos cuadros con la placa al máximo. Puede sacarle fps al juego: hay que medirlo antes de dejarlo de fábrica | Decidido |
| 24/12/2026 | Medir los fps del juego con y sin Mirilla | Decidido |

## Ideas

| Fecha | Qué | Estado |
| --- | --- | --- |
| 24/12/2026 | Más adelante, quizás, un sonido pequeño cuando entra un mensaje. No debería salir en la grabación ni en la transmisión | Por definir |
| 26/12/2026 | Fuente nativa de **Chat en pantalla** (`LayerKind::Chat`, igual que `LayerKind::Alerts` en `src/scene.rs` y `src/app/scene_ui.rs`): un widget propio dibujado por Mirilla (sin navegador) para mostrar los mensajes del chat dentro de la transmisión/grabación | Por definir |
| 25/12/2026 | Soporte para Stream Deck (investigación completa abajo, antes en `docs/streamdeck.md` de `origin/stream-deck`) | Por definir |
| 26/12/2026 | Rediseñar la pantalla grande en 16:9 (`docs/maqueta.html`): tarjetas separadas para `ESCENA`, `FUENTES`, `AUDIO` y `DESTINOS/CALIDAD/ACCIONES`; `Grabar también` junto a `Solo grabar`; píldora de avisos/errores con panel flotante en el header. Listo en la maqueta; pasar a Rust después de unir `revision` | Decidido |
| 26/12/2026 | Escenas: una sola fila de altura fija con scroll horizontal (`46px` en la maqueta), para que sumar escenas no empuje `FUENTES` ni `AUDIO` | Decidido |
| 26/12/2026 | Fuentes: sacar «Se ve» de al lado de cada casilla, mostrar ícono por tipo y acento amarillo en la seleccionada, en contenedor de lista oscuro | Decidido |
| 26/12/2026 | Fuentes: sacar el slider «Tamaño» de debajo de la lista (ya se ajusta desde la vista previa y en las propiedades de la fuente), para darle más alto a la lista | Decidido |
| 26/12/2026 | Audio: en su propia tarjeta con alto acotado, scroll interno y el menú «+» abriendo hacia arriba para no cortarse | Decidido |

### Investigación: Mirilla y Stream Deck (25/12/2026)

No hay nada programado ni probado con un Stream Deck real.

- **Opción 1 (sin código, atajos de teclado):** el Stream Deck puede mandar combinaciones como `Ctrl+Alt+R`. Cubre grabar, pausar, transmitir, repetición, foto, micrófono, pulsar para hablar, chat, controles, ventanita y hasta 6 escenas. Sin tecla de fábrica: prender y guardar la repetición, controles, pulsar para hablar y escenas 4–6 (se asignan en **Ajustes › Atajos**). Límites: el botón no muestra estado; con Ajustes abiertos y sin sesión activa los atajos se sueltan (`hotkeys_wanted` en `src/app.rs`). Falta probar si un juego como administrador o un anti-trampas ignora teclas simuladas.
- **Opción 2 (plugin propio, dificultad media):**
  - Canal en Mirilla: un *named pipe* con mensajes JSON limitado al usuario de Windows (preferido a un WebSocket local para evitar conexiones desde páginas del navegador). Las acciones entrarían por la cola de atajos (`enum Action` y `on_key` en `src/app.rs`), y lo nuevo sería publicar el estado.
  - Plugin en TypeScript con el [SDK oficial de Elgato](https://docs.elgato.com/streamdeck/sdk/introduction/getting-started/) (Node.js 24, Stream Deck 7.1+, `net.connect` al *named pipe*). Alternativa no oficial en Rust: [openaction](https://github.com/OpenActionAPI/rust). Con `ApplicationsToMonitor` detecta `mirilla.exe`.
  - Primera versión (5 botones): grabar, transmitir, micrófono, escena (con lista) y guardar repetición. Afuera: perillas de Stream Deck +, chat en botones y control desde otra PC.
  - Publicación: primero en GitHub Releases; en la tienda pide organización, acuerdo, [revisión](https://docs.elgato.com/maker-console/review-process) (4–10 días hábiles) y reglas de nombres/íconos. Los UUID no se pueden cambiar después de publicar.
- **Por decidir:**
  - [ ] ¿Hay un Stream Deck para probar?
  - [ ] ¿TypeScript (recomendado, mantenido por Elgato) o Rust?
  - [ ] ¿El plugin va en este repositorio o en uno aparte?
  - [ ] ¿El canal viene prendido o se activa en Ajustes?
  - [ ] ¿Cómo convive el DRM de la tienda (activado de fábrica en plugins nuevos) con la licencia MIT?
- **Para retomar:** volver a mirar versiones del SDK y reglas de la tienda, resolver lo por decidir, hacer primero el canal con pruebas y nota en `SECURITY.md`, y después el plugin.
