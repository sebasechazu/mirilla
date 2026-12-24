<p align="center">
  <img src="docs/images/mirilla-icono.svg" width="112" alt="Ícono de Mirilla: un ojo con la pupila roja">
</p>

<h1 align="center">Mirilla</h1>

<p align="center">
  <b>Grabá y transmití tus juegos con un solo monitor.</b><br>
  Los controles y el chat en una ventanita que ves vos y tu público no.
</p>

<p align="center">
  <a href="https://sebasechazu.github.io/mirilla/"><img src="docs/images/mirilla-maqueta.jpg" width="860" alt="Maqueta: la ventanita de Mirilla con la grabación, los controles y el chat, sobre un videojuego"></a>
</p>

<p align="center">
  <sub>Es una maqueta: la ventanita todavía no existe en el programa. La imagen del juego es de <a href="docs/CREDITOS.md">Veloren</a>.</sub>
</p>

<p align="center">
  <a href="https://sebasechazu.github.io/mirilla/"><b>Ver la maqueta</b></a>
</p>

---

## La idea

Con un solo monitor, el juego ocupa toda la pantalla. Para saber si estás grabando o leer el chat
tenés que salir del juego, o ponerlos encima y que los vea todo el mundo.

Mirilla es para que la baje cualquiera. Va a tener dos momentos:

1. **Preparar:** una pantalla grande con vista previa, para acomodar el juego, la cámara y las demás
   fuentes, y elegir cómo transmitís.
2. **En vivo o grabando:** al empezar, esa pantalla se achica sola y queda la ventanita. Un botón la agranda
   de nuevo sin cortar nada, y al terminar vuelve sola.

Va a mostrar una ventanita flotante sobre el juego que no sale en la grabación ni en la
transmisión. Va a tener:

- **Estado:** si estás grabando o en vivo, hace cuánto, y si se pierden cuadros.
- **Lugar:** encima del juego, si está en «ventana sin bordes». Si no se va a ver, Mirilla te avisa.
- **Controles:** terminar, pausar, silenciar el micrófono, sacar una foto, cambiar de escena y volver a la
  pantalla grande.
- **Chat:** los últimos mensajes de Twitch, solo para leer. El de YouTube llega más
  adelante. Si lo colapsás, una campanita muestra cuántos mensajes nuevos entraron.
- **Tamaño:** es una tirita de una línea. Al tocar el tiempo se abren los controles, y al tocar la campanita, el chat.

## En qué estado está

El proyecto recién arranca. El código de hoy es el de [RustKam](https://github.com/IbnkbarProject/RustKam)
1.1.0, el programa en el que se basa, y todavía no tiene cambios. Por eso, al abrirlo, la ventana,
el ícono y el ejecutable siguen diciendo RustKam.

| | Estado |
| --- | --- |
| Grabar la pantalla, una ventana o la cámara | Heredado |
| Transmitir por RTMP o RTMPS, también a varios destinos | Heredado |
| Escenas, mezclador de audio, repetición instantánea y atajos globales | Heredado |
| Codificar con la placa de video (H.264, HEVC y AV1) | Heredado |
| Ocultar la ventana principal de la captura mientras grabás o transmitís | Heredado |
| Nombre, ícono e instalador propios en el programa | Planeado |
| Sacar TikTok LIVE y el celular como fuente | Planeado: hoy siguen en el código |
| Seguir en Windows y en Linux | Decidido: se conserva el código de Linux |
| Sacar el buscador de tipografías y la mejora de resolución después de grabar | Planeado: hoy siguen en el código |
| Transmitir solo a Twitch y YouTube, sin Kick, Facebook Live ni servidor personalizado | Planeado: hoy siguen en el código |
| Sacar las fuentes de navegador y dibujar las alertas de Twitch | Planeado |
| Dejar solo español e inglés | Planeado: hoy tiene 12 idiomas |
| La pantalla para preparar y la ventanita flotante | Planeado: por ahora son una maqueta |

Todavía no hay versiones para descargar.

## Requisitos

- Windows 10 versión 2004 o más nuevo, o Windows 11, de 64 bits.
- Linux: versiones y escritorios por definir.
- Se recomienda una placa con codificador por hardware (NVIDIA NVENC, Intel Quick Sync o AMD AMF).
  Sin eso, el programa codifica con el procesador y usa mucha más CPU.
- Microsoft Edge, para las fuentes de navegador, hasta que se saquen.

## Compilarlo

Necesitás [Rust](https://rustup.rs/) 1.95 o más nuevo. En Windows, las Build Tools de Visual Studio, con la
opción *Desarrollo para el escritorio con C++*. En Linux, las bibliotecas de GStreamer y de escritorio que pide cada
dependencia (la lista exacta está por definir).

```sh
git clone https://github.com/sebasechazu/mirilla.git
cd mirilla
cargo build --release
```

El ejecutable queda en `target\release\rustkam.exe`.

Hasta que el programa tenga su propia identidad, tené en cuenta dos cosas:

- Guarda la configuración en `%APPDATA%\rustkam`, la misma carpeta que RustKam. Si tenés RustKam
  instalado, los dos comparten los ajustes.
- **Archivo › Buscar actualizaciones** busca versiones de RustKam, no de Mirilla.

Para correr las pruebas:

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

## Colaborar

Los errores y las ideas van en los [issues](https://github.com/sebasechazu/mirilla/issues). Antes de
mandar un cambio, leé [CONTRIBUTING.md](CONTRIBUTING.md). Lo que se va planificando
está en [cambios.md](cambios.md).

## Créditos y licencia

Mirilla se basa en [RustKam](https://github.com/IbnkbarProject/RustKam), de IbnkbarProject, que a su
vez se basa en [Obs Lite](https://github.com/25Dark25/ObsLite), de Darkk. La captura, la
codificación, el audio y la interfaz de hoy son trabajo de esos proyectos. Gracias a los dos.

Mirilla es un proyecto independiente. No está afiliado a RustKam, a Obs Lite ni a OBS Project, y
ninguno de ellos lo respalda.

El código tiene licencia [MIT](LICENSE), con los avisos de autor originales. La imagen del juego
usada en la maqueta tiene [su propia licencia](docs/CREDITOS.md). Las bibliotecas que usa el programa
conservan las suyas.
