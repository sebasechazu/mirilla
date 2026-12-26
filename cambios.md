# Cambios, mejoras e ideas

Todo lo que se va planificando para Mirilla. Qué es el producto está en [PRODUCT.md](PRODUCT.md), y lo
que ya salió en cada versión, en [CHANGELOG.md](CHANGELOG.md).

Estados: **decidido**, **por definir** y **hecho**.

## Cambios

| Fecha | Qué | Estado |
| --- | --- | --- |
| 24/12/2026 | El programa se llama Mirilla | Decidido |
| 24/12/2026 | Mirilla es para que la baje cualquiera, no solo para uso propio | Decidido |
| 24/12/2026 | En Windows pide Windows 10 versión 2004 o más nuevo, o Windows 11 | Decidido |
| 24/12/2026 | Mirilla es solo para Windows. Se saca el código de Linux | Decidido |
| 24/12/2026 | El plan por etapas está en [PRODUCT.md](PRODUCT.md#plan-por-etapas) | Decidido |
| 24/12/2026 | Se suma una Etapa 2.5 de limpieza y reestructuración antes de la Etapa 3 (partir `src/app.rs` y quitar restos de Linux) | Decidido |
| 24/12/2026 | Cada etapa del plan va en una rama aparte de `main`, que se une al terminar la etapa | Decidido |
| 24/12/2026 | Repositorio propio: nombre, README, documentos y plantillas | Hecho |
| 24/12/2026 | Maqueta de la ventanita [publicada](https://sebasechazu.github.io/mirilla/) | Hecho |
| 24/12/2026 | La maqueta muestra cómo se ve y cómo se usa, sin textos de documentación | Decidido |
| 24/12/2026 | Identidad propia en el programa: que deje de decir RustKam | Decidido |
| 24/12/2026 | El ejecutable, el instalador y la carpeta de datos se llaman Mirilla, separados de los de RustKam | Decidido |
| 24/12/2026 | Ícono: [un ojo con la pupila roja de REC](docs/images/mirilla-icono.svg) | Decidido |
| 24/12/2026 | Colores: verde azulado oscuro `#0f3b40`, amarillo `#ffd35c` y rojo `#e5484d` para lo que se graba o está en vivo | Decidido |
| 24/12/2026 | Ícono y colores nuevos en la maqueta y el README | Hecho |
| 24/12/2026 | Poner el ícono y los colores en el programa | Hecho |
| 24/12/2026 | Ventanita flotante con estado de la grabación, controles y chat, sin cámara | Decidido |
| 24/12/2026 | La ventanita no sale en la grabación ni en la transmisión | Decidido |
| 24/12/2026 | Antes de transmitir, una pantalla grande con vista previa para acomodar el juego, la cámara y las demás fuentes, y elegir la configuración | Decidido |
| 24/12/2026 | Al empezar a transmitir, esa pantalla se transforma sola en la ventanita | Decidido |
| 24/12/2026 | La cámara puede salir en la transmisión. Lo que no lleva cámara es la ventanita | Decidido |
| 24/12/2026 | Un botón en la ventanita para volver a la pantalla grande sin cortar la transmisión. En vivo, la grande tampoco la ve el público y tiene cómo volver a la ventanita | Decidido |
| 24/12/2026 | Al grabar sin transmitir, la pantalla también se achica. Ahí la ventanita va sin el estado de en vivo ni el chat | Decidido |
| 24/12/2026 | Al terminar, vuelve la pantalla grande | Decidido |
| 24/12/2026 | Los dos momentos, preparar y en vivo, en la maqueta | Hecho |
| 24/12/2026 | Mirilla recomienda jugar en «ventana sin bordes» ([por qué](PRODUCT.md#la-ventanita-sobre-el-juego)) | Decidido |
| 24/12/2026 | Mirilla avisa si la ventanita no se puede ver sobre el juego | Decidido |
| 24/12/2026 | Tocar la ventanita no saca al juego de foco | Decidido |
| 24/12/2026 | Hay atajos de teclado para todos los controles de la ventanita ([cuáles hay y cuáles faltan](PRODUCT.md#los-atajos-de-teclado)) | Decidido |
| 24/12/2026 | Los atajos usan Ctrl+Alt más R (grabar), P (pausar), T (transmitir), V (agrandar), C (chat), M (micrófono) y F (foto). Se cambian en Ajustes | Decidido |
| 24/12/2026 | Las escenas usan Ctrl+Shift+1, 2 y 3, para no tapar &#124;, @ y # en el teclado de España ([por qué](PRODUCT.md#los-atajos-de-teclado)) | Decidido |
| 24/12/2026 | Esas teclas, andando en la maqueta | Hecho |
| 24/12/2026 | Antes de publicar, probar la ventanita con juegos que tengan anti-trampas | Decidido |
| 24/12/2026 | La recomendación, en la maqueta | Hecho |
| 24/12/2026 | La ventanita se mueve arrastrándola, como en la maqueta | Decidido |
| 24/12/2026 | El diseño de la ventanita queda como está en la [maqueta](https://sebasechazu.github.io/mirilla/) | Decidido |
| 24/12/2026 | El chat sale solo de Twitch y YouTube | Decidido |
| 24/12/2026 | El chat es solo para leer | Decidido |
| 24/12/2026 | El chat se puede colapsar | Decidido |
| 24/12/2026 | Los controles también se colapsan, por separado del chat | Decidido |
| 24/12/2026 | Con todo colapsado, la ventanita queda lo más chica posible, para tapar poco | Decidido |
| 24/12/2026 | Con todo colapsado queda [una tirita](PRODUCT.md#la-tirita) con el tiempo, los mensajes nuevos y una señal si algo anda mal | Decidido |
| 24/12/2026 | La tirita abre solo lo que se toca: el tiempo abre los controles y la campanita abre el chat. Con otro toque se cierra | Decidido |
| 24/12/2026 | Los controles y el chat pueden estar abiertos a la vez, pero nunca se abren juntos con un solo toque | Decidido |
| 24/12/2026 | La tirita queda siempre a la vista y no cambia de lugar al abrir o cerrar | Decidido |
| 24/12/2026 | Tocar la señal de que algo anda mal abre los controles | Decidido |
| 24/12/2026 | Al empezar se ve la tirita sola, con todo cerrado, como en la maqueta | Decidido |
| 24/12/2026 | La tirita y sus dos zonas, en la maqueta | Hecho |
| 24/12/2026 | Agregar, quitar y renombrar escenas, y agregar, quitar y ordenar fuentes, en la maqueta | Hecho |
| 24/12/2026 | En vivo, se cambia de escena desde los controles de la ventanita, sin cortar la transmisión. El botón está solo si hay más de una escena | Decidido |
| 24/12/2026 | El cambio de escena desde la ventanita, en la maqueta | Hecho |
| 24/12/2026 | Los [Ajustes](PRODUCT.md#los-ajustes) con sus seis páginas, en la maqueta | Hecho |
| 24/12/2026 | Se quedan todas las resoluciones y fps, el audio de un solo programa, los filtros de audio por canal y la transición entre escenas | Decidido |
| 24/12/2026 | Se sacan los perfiles, prender la repetición al abrir y grabar con los ajustes de la transmisión ([qué se pierde](PRODUCT.md#lo-que-se-saca-y-qué-se-pierde)) | Decidido |
| 24/12/2026 | El codificador a la vista en Grabación y en Transmisión: Automático, NVIDIA, AMD, Intel o Procesador | Decidido |
| 24/12/2026 | Esas opciones y el codificador, en la maqueta | Hecho |
| 24/12/2026 | Qué ajustes quedan a la vista y cuáles van plegados en «Avanzado», como en la maqueta | Decidido |
| 24/12/2026 | Al empezar a transmitir con una grabación en curso que no sirve para transmitir, el programa pregunta, la guarda y sigue en un archivo nuevo | Decidido |
| 24/12/2026 | Ocultarse de la captura queda siempre prendido, sin opción para apagarlo ([qué cambia](PRODUCT.md#ocultarse-de-la-captura)) | Decidido |
| 24/12/2026 | Con el chat colapsado, una campanita muestra cuántos mensajes nuevos entraron | Decidido |
| 24/12/2026 | La campanita no suena: hace un movimiento cuando entra un mensaje nuevo | Decidido |
| 24/12/2026 | El chat arranca por Twitch. El de YouTube se suma después ([por qué](PRODUCT.md#cómo-se-conecta)). Transmitir a YouTube no cambia | Decidido |
| 24/12/2026 | Más adelante, cómo se suma el chat de YouTube ([la recomendación](PRODUCT.md#cómo-se-conecta)) | Por definir |
| 24/12/2026 | Sacar TikTok LIVE | Decidido |
| 24/12/2026 | Sacar el celular como fuente | Decidido |
| 24/12/2026 | Sacar el código de Linux | Decidido |
| 24/12/2026 | Transmitir solo a Twitch y YouTube: se sacan Kick y Facebook Live | Decidido |
| 24/12/2026 | Sacar el servidor de transmisión personalizado | Decidido |
| 24/12/2026 | Se quedan las escenas | Decidido |
| 24/12/2026 | Se sacan del todo las fuentes de navegador. Las alertas las dibuja Mirilla ([qué se pierde](PRODUCT.md#las-alertas)) | Decidido |
| 24/12/2026 | La fuente «Alertas», sin página web, en la maqueta | Hecho |
| 24/12/2026 | Sacar el buscador de tipografías. Las fuentes de texto siguen, con las tipografías instaladas en Windows | Decidido |
| 24/12/2026 | Sacar la mejora de resolución después de grabar | Decidido |
| 24/12/2026 | Solo español e inglés, en lugar de 12 idiomas. Los dos ya están escritos en el código | Decidido |
| 25/12/2026 | El programa se tiene que ver como la maqueta: la distribución, los íconos, la letra y los botones, no solo los colores | Decidido |
| 25/12/2026 | La pantalla grande, la ventanita y los Ajustes, rehechos como en la maqueta ([cómo](DESIGN.md)) | Hecho |
| 25/12/2026 | Lo que la maqueta no muestra (foto, repetición, estadísticas, diagnóstico, exportar) queda en un botón «⋯» de la pantalla grande | Hecho |
| 25/12/2026 | Los Ajustes se guardan al cerrarlos, como en la maqueta, sin Aceptar ni Cancelar | Hecho |
| 25/12/2026 | `main` es la versión estable: cada push publica una versión, desde la 0.1.0. Lo que está en prueba va en ramas aparte ([cómo](CONTRIBUTING.md#ramas-y-versiones)) | Hecho |
| 25/12/2026 | README como el de un programa de código abierto: qué hace, cómo funciona y dónde bajarla, sin las etapas internas | Hecho |
| 25/12/2026 | El sitio, con la imagen del programa | Hecho |
| 25/12/2026 | El historial de RustKam, aparte, en [docs/historial-rustkam.md](docs/historial-rustkam.md) | Hecho |
| 25/12/2026 | Probar en Windows lo que no se ve en las imágenes: la forma de la ventanita, arrastrarla y que el público no la vea | Por definir |
| 25/12/2026 | El chat de Twitch se conecta con un botón y un código. El ID de Mirilla en Twitch va adentro del programa ([cómo](PRODUCT.md#la-cuenta-de-twitch)) | Hecho |
| 25/12/2026 | El chat vacío de la ventanita lleva a conectar la cuenta, también en vivo | Hecho |
| 25/12/2026 | Conectar el chat, paso por paso, en la maqueta | Hecho |
| 25/12/2026 | Probar el chat de Twitch con una cuenta real: conecta y muestra los mensajes | Hecho |
| 25/12/2026 | Probar las cuatro alertas de Twitch con una cuenta real | Por definir |
| 25/12/2026 | Los controles de la ventanita se cierran solos a los 5 segundos sin el puntero encima. El chat no | Hecho |
| 25/12/2026 | Toda la ventanita, translúcida, para ver un poco lo de atrás | Hecho |
| 25/12/2026 | El chat, más espaciado y sin la etiqueta de la plataforma en cada mensaje | Hecho |
| 25/12/2026 | Transmitir Valorant, que usa Vanguard: anduvo sin problemas | Hecho |
| 25/12/2026 | Si la cámara deja de mandar imágenes, Mirilla la abre de nuevo sola y, si no vuelve, avisa. Falta verlo con una cámara que se trabe de verdad | Hecho |
| 26/12/2026 | Primera transmisión con la 0.1.1, de 8 minutos a Twitch en 1080p a 60 fps: el video, el micrófono y la cámara anduvieron bien. Se perdieron 39 de unos 30.000 cuadros, y ninguno por la conexión | Hecho |
| 26/12/2026 | La versión base ya está. Lo que sigue son mejoras y arreglos | Decidido |
| 26/12/2026 | Antes de seguir con los cambios, Mavis revisa el código completo, para corregir y mejorar. Antes lo revisaron Claude y Gemini | Hecho |
| 26/12/2026 | Arreglar los parpadeos de la captura de pantalla: en la 0.1.1, algunos cuadros salen oscuros y sin puntero. Los valores coinciden con convertir de más los colores sRGB (`copy`, en `src/win/duplication.rs`) | Hecho |
| 26/12/2026 | Ocultar de la captura también las ventanas que abre Mirilla, como «Guardar como»: en vivo se vio, con las carpetas de la persona | Hecho |
| 26/12/2026 | Que el aviso de placa al límite no pida un tope de 60 fps si el juego ya va por debajo | Hecho |
| 26/12/2026 | Elegir la categoría (el juego) de Twitch desde Mirilla: hoy queda la última que tenía el canal. Pide un permiso más de Twitch, así que hay que volver a conectar la cuenta | Hecho |
| 26/12/2026 | Cambiar de micrófono sin cortar la transmisión ni la grabación. Hoy la elección se bloquea al empezar | Hecho |
| 26/12/2026 | Que Mirilla muestre qué micrófono está usando: con «Predeterminado» usa el que elige Windows, y al enchufar una cámara con micrófono pasó a ser ese | Hecho |
| 26/12/2026 | Que los filtros de audio se encuentren más fácil: ya están, pero escondidos en el clic derecho sobre el nombre del canal | Hecho |
| 26/12/2026 | Sumar los filtros de OBS que faltan: ecualizador para el audio, y corrección de color para la cámara | Hecho |
| 26/12/2026 | Sacar «Exportar los ajustes…» del menú «⋯»: es un resto de RustKam. El programa no los importa: solo sirve copiar el archivo a mano junto a la versión portable. Lo decidido era [no tener perfiles](PRODUCT.md) | Hecho |
| 26/12/2026 | Repasar los Ajustes y el menú «⋯», y dejar solo lo que se usa. «Abrir la carpeta de grabaciones» se queda | Decidido |
| 26/12/2026 | «Buscar versiones nuevas»: queda como está. Anda con el GitHub de Mirilla, viene apagado al abrir y se puede buscar desde el menú «⋯» | Decidido |
| 26/12/2026 | Agregar a las fuentes y al audio un programa que todavía no está abierto. Hoy solo se listan los que tienen una ventana abierta, suenen o no | Hecho |
| 26/12/2026 | Probar con una transmisión de verdad lo de la 0.1.2: parpadeos, «Guardar como», micrófono en vivo y categoría de Twitch | Por definir |
| 26/12/2026 | Mandar la transmisión a Twitch cifrada (RTMPS). Hoy la clave viaja sin cifrar. Hay que probarlo con una cuenta antes de cambiarlo | Por definir |

## Mejoras

| Fecha | Qué | Estado |
| --- | --- | --- |
| 24/12/2026 | Si Windows no logra ocultar la ventanita, aparece igual, y Mirilla avisa antes de empezar que el público la puede ver ([cómo](PRODUCT.md#si-windows-no-logra-ocultarla)) | Decidido |
| 24/12/2026 | La configuración nunca se ve: si no se puede ocultar, ni Ajustes ni la pantalla grande se abren hasta terminar | Decidido |
| 24/12/2026 | Mirilla busca versiones nuevas en su propio GitHub, nunca las de RustKam. Viene apagado y nunca instala sin preguntar ([qué hay que cambiar](PRODUCT.md#las-versiones-nuevas)) | Decidido |
| 24/12/2026 | «Buscar versiones nuevas al abrir», en los Ajustes de la maqueta | Hecho |
| 24/12/2026 | La optimización es fundamental: Mirilla tiene que andar bien en PCs modestas ([criterio](PRODUCT.md#rendimiento)) | Decidido |
| 24/12/2026 | La PC de medida: 8 GB de memoria, sin placa de video aparte, transmitiendo en 720p a 30 fps. Es una meta para probar, todavía sin medir | Decidido |
| 24/12/2026 | Alertas propias de Twitch, sin navegador: seguidores, suscripciones, bits y raids | Decidido |
| 24/12/2026 | Si la conexión no alcanza, la calidad baja un rato y después vuelve, en lugar de perder cuadros | Decidido |
| 24/12/2026 | Mientras la conexión no alcanza, baja también la calidad de la grabación, porque comparten el video ([por qué](PRODUCT.md#para-hacer-la-calidad-que-se-adapta)) | Decidido |
| 24/12/2026 | «Probar mi PC» mide también la subida y dice si alcanza para las plataformas marcadas | Decidido |
| 24/12/2026 | Si el juego usa toda la placa, Mirilla avisa y sugiere un tope de fps | Decidido |
| 24/12/2026 | La subida y el aviso de placa al límite, en la maqueta | Hecho |
| 24/12/2026 | Con la ventanita, la vista previa se apaga, y vuelve al agrandar ([por qué](PRODUCT.md#rendimiento)) | Decidido |
| 24/12/2026 | La tirita se redibuja solo si cambia algo, como el tiempo o un mensaje | Decidido |
| 24/12/2026 | Mirilla avisa si el video lo codifica el procesador en lugar de la placa de video, porque gasta mucho más | Decidido |
| 24/12/2026 | Calidad recomendada: una prueba corta de la PC antes de empezar elige entre 1080p y 720p, a 60 o 30 fps. Se puede cambiar | Decidido |
| 24/12/2026 | El botón para probar la PC, en la maqueta | Hecho |
| 24/12/2026 | Prioridad al grabar, para perder menos cuadros con la placa al máximo. Puede sacarle fps al juego: hay que medirlo antes de dejarlo de fábrica | Decidido |
| 24/12/2026 | Sacar el desenfoque de movimiento | Decidido |
| 24/12/2026 | Medir los fps del juego con y sin Mirilla | Decidido |

## Ideas

| Fecha | Qué | Estado |
| --- | --- | --- |
| 24/12/2026 | Más adelante, quizás, un sonido pequeño cuando entra un mensaje. No debería salir en la grabación ni en la transmisión | Por definir |
