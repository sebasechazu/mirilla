# Cambios

Acá se anotan los cambios de Mirilla que se notan al usarla. El formato sigue
[Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/). Lo que está planificado va en
[cambios.md](cambios.md), y las versiones de RustKam, el proyecto del que parte el código, en
[su historial](docs/historial-rustkam.md).

## [0.1.0] - 2026-12-25

Primera versión pública de Mirilla, de prueba. Es para Windows de 64 bits: Windows 10 versión 2004 o más nuevo, o Windows 11.

### Qué trae

- **Ventanita flotante:** al empezar, la pantalla grande se achica a una tirita sobre el juego, con el tiempo, los controles y el chat. Mirilla le pide a Windows que no salga en la grabación ni en la transmisión.
- **Transmitir** a Twitch y YouTube, a los dos a la vez si querés, con reconexión y calidad que baja si la conexión no alcanza.
- **Grabar** en MP4 con la placa de video (H.264, HEVC o AV1), con pausa, repetición instantánea y fotos.
- **Escenas y fuentes:** pantalla, ventana o juego, cámara, imagen, texto y alertas de Twitch.
- **Audio** de la PC, del micrófono y de programas sueltos, con filtros y varias pistas.
- **Chat y alertas de Twitch**, solo para leer.
- **Atajos de teclado** que andan con el juego adelante.
- En español e inglés, con instalador o portable.

### Para tener en cuenta

- **Windows puede avisar al abrirla**, porque los archivos todavía no están firmados. Si aparece «Windows protegió su PC», tocá **Más información** y después **Ejecutar de todas formas**. Bajala solo de esta página.
- **No se probó con juegos que tengan anti-trampas.** No sabemos cómo reaccionan a una ventana que se oculta de la captura.
- **El chat y las alertas de Twitch no se probaron con una cuenta real.** Piden crear antes un ID de cliente propio, gratis, en Twitch ([cómo](https://github.com/sebasechazu/mirilla#el-chat-de-twitch)).
- La ventanita se ve sobre juegos en «ventana sin bordes», no en pantalla completa exclusiva.
- «Buscar versiones nuevas» todavía no encuentra las versiones de prueba, como esta.

[0.1.0]: https://github.com/sebasechazu/mirilla/releases/tag/v0.1.0
