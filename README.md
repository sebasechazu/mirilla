<p align="center">
  <img src="assets/icon.png" width="112" alt="Bolita, la mascota de Mirilla: un robotito pixelado con cabeza de cámara">
</p>

<h1 align="center">Mirilla</h1>

<p align="center">
  <b>Grabá y transmití tus juegos con un solo monitor.</b><br>
  Los controles y el chat quedan en una ventanita que ves vos y tu público no.
</p>

<p align="center">
  <a href="https://github.com/sebasechazu/mirilla/releases/latest"><b>Descargar para Windows</b></a> ·
  <a href="https://sebasechazu.github.io/mirilla/">Sitio web</a> ·
  <a href="CHANGELOG.md">Novedades</a> ·
  <a href="https://github.com/sebasechazu/mirilla/issues">Avisar de un error</a>
</p>

<p align="center">
  <a href="https://github.com/sebasechazu/mirilla/actions/workflows/release.yml"><img src="https://github.com/sebasechazu/mirilla/actions/workflows/release.yml/badge.svg?branch=main" alt="Estado de las pruebas"></a>
</p>

<p align="center">
  <img src="docs/images/mirilla-pantalla-grande.png" width="860" alt="La pantalla grande de Mirilla: vista previa del juego con la cámara; escenas, fuentes y audio; el título del stream, la categoría y el botón para empezar a transmitir">
</p>

<p align="center">
  <sub>Mirilla con datos de ejemplo. También podés <a href="https://sebasechazu.github.io/mirilla/maqueta.html">probarla en el navegador</a>. La imagen del juego es de <a href="docs/CREDITOS.md">Veloren</a>.</sub>
</p>

Mirilla es un programa libre y gratuito para Windows que graba la pantalla y transmite a Twitch y YouTube. Está pensado
para quien juega con un solo monitor: no hace falta salir del juego para saber si estás grabando, leer el chat o
silenciar el micrófono.

## Descargar

En la **[última versión](https://github.com/sebasechazu/mirilla/releases/latest)** hay tres archivos para elegir:

- **Instalador** (`.msi`, recomendado): se instala para tu usuario, sin permisos de administrador.
- **Portable** (`.zip`): lo descomprimís y abrís `mirilla.exe`.
- **Plugin de Stream Deck** (`.streamDeckPlugin`, opcional): se instala con doble clic en Elgato Stream Deck.

Todavía no está firmada, así que Windows puede mostrar «Windows protegió su PC». Para abrirla, tocá **Más información** y
después **Ejecutar de todas formas**.

**Necesitás** Windows 10 versión 2004 o más nuevo, o Windows 11, de 64 bits. Conviene tener una placa de video que codifique
(NVIDIA, AMD o Intel, también las integradas). Sin eso el video lo arma el procesador, y el juego puede andar más lento.

## Qué hace

- **Transmite** a Twitch y YouTube, a los dos a la vez si querés. Se reconecta si se corta, y baja la calidad un rato si la
  conexión no alcanza.
- **Graba** en MP4 con H.264, HEVC o AV1, hasta 120 fps. Si se corta la luz, al volver a abrirla repara la última grabación.
- **Repetición instantánea:** guarda los últimos segundos de lo que acaba de pasar.
- **Escenas y fuentes:** pantalla, ventana o juego, cámara (con fondo verde), imágenes, texto, alertas de Twitch y **chat en pantalla** nativo (sin navegador).
- **Audio:** el juego, el micrófono, todo el sistema y hasta 8 programas por separado, cada uno con su volumen, reducción de ruido,
  ecualizador, compresor y varias pistas.
- **Música sin VOD:** elegís qué se escucha en el vivo y no queda en el video que guarda Twitch, por ejemplo Spotify.
- **Chat de Twitch y YouTube** en la ventanita, sin abrir un navegador: con el chat cerrado, los mensajes nuevos asoman en un aviso compacto de 1 línea y (si lo activás) un sonido suave que no sale en el video. En Twitch también trae alertas.
- **Título y categoría de Twitch:** los ponés antes de empezar o los cambiás en vivo, sin entrar a la página. Si el título cambió desde otro lado, pregunta antes de pisarlo.
- **Stream Deck:** canal local opcional (`\\.\pipe\mirilla-control`, sin puertos de red) y plugin oficial en TypeScript para grabar, pausar, transmitir, silenciar el micrófono, cambiar de escena, guardar repeticiones, sacar capturas, agrandar la ventanita y abrir el chat.
- **Probar mi PC:** mira tu placa y la subida que le digas, y te recomienda una calidad.

Está en español e inglés.

## Cómo funciona

<img src="docs/images/mirilla-ventanita.png" width="300" align="right" alt="La ventanita de Mirilla sobre el juego: la tirita con el tiempo y la campanita, los controles y el chat">

**1. Preparás.** En la pantalla grande acomodás el juego, la cámara y el audio, y elegís a dónde transmitir.

**2. Jugás.** Al empezar, esa pantalla se achica sola a una tirita sobre el juego:

- Tocás el **tiempo** y se abren los controles: terminar, pausar, micrófono, foto, escena y agrandar.
- Tocás la **campanita** y se abre el chat. Cerrado, te cuenta los mensajes nuevos.
- Los clics no le sacan el foco al juego, y si algo anda mal aparece una señal al lado del tiempo.

Al terminar, vuelve la pantalla grande.

**Por qué tu público no la ve:** Mirilla le pide a Windows que deje esa ventana afuera de cualquier captura. Si Windows
no puede, te avisa antes de empezar.

**Poné el juego en «ventana sin bordes».** En pantalla completa puede que la ventanita se vea igual: con
Call of Duty, en una PC, se vio. Pero si el juego usa la pantalla completa exclusiva, tapa todo lo demás.

<br clear="right">

## Atajos de teclado

Andan con el juego adelante y se cambian en **Ajustes › Atajos**.

| Tecla | Qué hace |
| --- | --- |
| `Ctrl+Alt+R` | Empezar o terminar de grabar |
| `Ctrl+Alt+P` | Pausar o seguir |
| `Ctrl+Alt+T` | Empezar o terminar de transmitir |
| `Ctrl+Alt+V` | Agrandar o volver a la ventanita |
| `Ctrl+Alt+C` | Abrir o cerrar el chat |
| `Ctrl+Alt+M` | Silenciar el micrófono |
| `Ctrl+Alt+F` | Sacar una foto |
| `Ctrl+Shift+1`, `2`, `3` | Cambiar de escena |

## El chat de Twitch y YouTube

**Twitch:**
1. En **Ajustes › Transmisión › Chat y alertas**, tocá **Conectar**. Se abre Twitch en tu navegador.
2. Entrá con tu cuenta, fijate que el código sea el que muestra Mirilla y aceptá.
3. En Ajustes queda «Conectado como» y tu usuario. Los mensajes y las alertas aparecen cuando transmitís a Twitch.

**YouTube (el chat y el título):**
1. En **Ajustes › Transmisión › Avanzado**, pegá tu **ID propio de YouTube** (cliente OAuth de escritorio de Google Cloud; y el secreto si tu proyecto lo exige).
2. En **Ajustes › Transmisión › Chat de YouTube**, tocá **Conectar** y aceptá el permiso en el navegador. Sirve para leer el chat y cambiar el título de la transmisión; Mirilla no escribe en el chat.

El chat es solo para leer y unifica los mensajes de ambas plataformas en la ventanita y en la fuente «Chat en pantalla».

## Stream Deck

1. En **Ajustes › General**, activá **Permitir control local (Stream Deck)**.
2. Instalá el archivo `.streamDeckPlugin` de la [última versión](https://github.com/sebasechazu/mirilla/releases/latest) con doble clic (o compilalo desde [streamdeck-plugin/](streamdeck-plugin/README.md)).
3. Arrastrá los botones que quieras. En cada botón **Escena**, elegí cuál en sus ajustes, abajo en la ventana de Stream Deck.

Si un botón muestra un signo de admiración, no hay conexión: **Abrí Mirilla** quiere decir que está cerrada, y **Permití
control**, que falta el paso 1. Necesita Stream Deck 6.6 o más nuevo.

## Qué falta probar

- **Otros juegos con anti-trampas.** Con Valorant y con Call of Duty, que usan sistemas distintos, anduvo sin problemas en una PC.
  De los demás no sabemos cómo reaccionan a una ventana que se oculta de la captura.
- **Las alertas de Twitch** con una cuenta real. El chat ya se probó y anda.
- **YouTube:** la transmisión y el chat.
- **El rendimiento** en PCs modestas y con placas de las tres marcas.

Si la usás en alguno de esos casos, [contanos cómo te fue](https://github.com/sebasechazu/mirilla/issues). El informe de
**⋯ › Diagnóstico** ayuda mucho.

## Tus datos

Mirilla se conecta solo a donde transmitís, a Twitch y/o YouTube si activás sus chats, y a GitHub si buscás versiones nuevas. No junta
estadísticas de uso. Las claves de transmisión se guardan cifradas en tu PC. Más detalles en [SECURITY.md](SECURITY.md).

## Por dentro

Está escrita en [Rust](https://www.rust-lang.org/), con la interfaz en [egui](https://github.com/emilk/egui). Usa lo que
Windows ya trae, sin navegador adentro ni FFmpeg:

| Parte | Con qué |
| --- | --- |
| Captura de pantalla | Windows Graphics Capture y Desktop Duplication |
| Armado de la imagen | Direct3D 11 |
| Codificación | Media Foundation, con NVENC, AMF o Quick Sync |
| Audio | WASAPI |
| Transmisión | RTMP y RTMPS propios |

### Compilarla

Necesitás [Rust](https://rustup.rs/) 1.95 o más nuevo y las Build Tools de Visual Studio, con la opción *Desarrollo para el
escritorio con C++*.

```sh
git clone https://github.com/sebasechazu/mirilla.git
cd mirilla
cargo build --release
```

El ejecutable queda en `target\release\mirilla.exe`. Las pruebas se corren con `cargo test --locked`.

## Colaborar

Los errores y las ideas van en los [issues](https://github.com/sebasechazu/mirilla/issues). Antes de mandar un cambio, leé
[CONTRIBUTING.md](CONTRIBUTING.md). Lo que está planificado está en [cambios.md](cambios.md).

## Créditos y licencia

Mirilla tiene licencia [MIT](LICENSE). Parte de su código viene de [RustKam](https://github.com/IbnkbarProject/RustKam), de
IbnkbarProject, que a su vez parte de [Obs Lite](https://github.com/25Dark25/ObsLite), de Darkk. Gracias a los dos. Es un
proyecto independiente, sin relación con ellos ni con OBS Project.

Las imágenes con el juego tienen [su propia licencia](docs/CREDITOS.md).
