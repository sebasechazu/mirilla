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
  <sub>Maqueta interactiva de referencia. La imagen del juego es de <a href="docs/CREDITOS.md">Veloren</a>.</sub>
</p>

<p align="center">
  <a href="https://sebasechazu.github.io/mirilla/"><b>Sitio web</b></a> ·
  <a href="https://sebasechazu.github.io/mirilla/maqueta.html"><b>Probar la maqueta interactiva</b></a>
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

Mirilla ya tiene implementadas las **Etapas 0 a 6** del [plan](PRODUCT.md#plan-por-etapas) y compila y pasa todas las pruebas en Windows vía CI. Todavía **no hay versión publicada**: falta validar con juegos reales, anti-trampas y firmar el ejecutable y el instalador ([checklist](docs/etapa-7-checklist.md)).

| | Estado |
| --- | --- |
| Grabar la pantalla, una ventana o la cámara | Hecho |
| Transmitir a Twitch y YouTube (también a varios destinos) | Hecho |
| Escenas, mezclador de audio, repetición instantánea y atajos globales | Hecho |
| Codificar con la placa de video (H.264, HEVC y AV1) | Hecho |
| Nombre, ícono, colores e instalador propios de Mirilla | Hecho |
| Chequeo de Windows 10 versión 2004+ (build 19041) o Windows 11 | Hecho |
| Solo Windows, sin Linux, TikTok LIVE, celular, Kick, Facebook, personalizado, navegador, buscador de tipografías, upscale, desenfoque, perfiles ni otros idiomas | Hecho |
| Pantalla de preparar y ventanita flotante (tirita con controles y chat) | Hecho (falta prueba con juegos reales) |
| Ajustes reorganizados en 6 páginas con «Avanzado» plegado y codificador compartido | Hecho |
| Chat y 4 alertas de Twitch por EventSub `wss://` (Device Code) | Hecho (falta prueba con Client ID real) |
| Vista previa apagada en ventanita, prioridad al grabar, aviso CPU y calidad adaptable | Hecho (falta medir en juegos reales) |
| Pruebas con juegos/anti-trampas y firma del instalador | Pendiente ([Etapa 7](docs/etapa-7-checklist.md)) |

## Requisitos

- Windows 10 versión 2004 (compilación 19041) o más nuevo, o Windows 11, de 64 bits.
- Se recomienda una placa con codificador por hardware (NVIDIA NVENC, Intel Quick Sync o AMD AMF).
  Sin eso, el programa codifica con el procesador y usa mucha más CPU.

## Compilarlo

Necesitás [Rust](https://rustup.rs/) 1.95 o más nuevo y las Build Tools de Visual Studio, con la
opción *Desarrollo para el escritorio con C++*.

```sh
git clone https://github.com/sebasechazu/mirilla.git
cd mirilla
cargo build --release
```

El ejecutable queda en `target\release\mirilla.exe`.

- La configuración se guarda en `%APPDATA%\mirilla\settings.json` (o en un `settings.json` al lado
  del ejecutable si usás la versión portable).
- **Archivo › Buscar actualizaciones** consulta las versiones publicadas de Mirilla en este
  repositorio (y viene apagado al iniciar).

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
