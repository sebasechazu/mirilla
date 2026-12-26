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
| 25/12/2026 | Soporte para Stream Deck (investigación completa abajo, antes en `docs/streamdeck.md` de `origin/stream-deck`) | Por definir |
| 26/12/2026 | Rediseñar la parte derecha de la pantalla grande (escenas, fuentes y audio) para que se vea más ordenada y linda, con cada parte bien separada. Hoy Fuentes y Audio parecen una sola cosa. Queda en el mismo lugar: el diseño general está bien. Primero, verlo en la maqueta | Por definir |
| 26/12/2026 | Escenas: al agregar varias, los botones pasan a más de un renglón y empujan lo de abajo. Que sumar escenas no agrande esa parte ni se encime con el resto | Por definir |
| 26/12/2026 | Fuentes: sacar las palabras «Se ve» de al lado de cada casilla. Con la casilla alcanza | Por definir |
| 26/12/2026 | Fuentes: donde aparecen la cámara y la pantalla no se ve como una lista. Falta confirmar qué se espera ver ahí | Por definir |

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
