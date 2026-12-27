# Qué falta probar en Windows

Todo el código de las Etapas 0 a 6 compila y pasa `cargo test`, `cargo clippy` y `cargo build --release` en Windows vía CI.
La 0.1.0 sale sin firmar. Esta lista reúne lo que todavía **hay que verificar a mano en Windows**.

## 1. Sistemas operativos

- [ ] Windows 10 versión 2004 (build 19041) x64: el instalador instala, actualiza y desinstala limpio.
- [ ] Windows 11 x64: el instalador instala, actualiza y desinstala limpio.
- [ ] Versión anterior a 2004 (simulada o VM): tanto `mirilla.exe` como el instalador avisan y no continúan.

## 2. La ventanita sobre juegos reales

- [x] Con un juego en **ventana sin bordes**: la tirita se ve encima y no sale en la grabación ni en la transmisión (26/12/2026).
- [ ] Tocar la tirita, abrir Controles o Chat **no saca al juego de foco** (`WS_EX_NOACTIVATE`).
- [x] La ventanita se ve como en la maqueta: esquinas redondeadas, sin barra de título y sin un recuadro alrededor (26/12/2026).
- [ ] Al empezar, la pantalla grande se convierte en la tirita; al agrandar o terminar, vuelve al tamaño y lugar que tenía.
- [x] Arrastrar la tirita la mueve (26/12/2026).
- [ ] Arrastrar la tirita **no** abre ni cierra Controles/Chat.
- [ ] Al bajar la tirita a la mitad inferior de la pantalla, los paneles se abren hacia arriba.
- [ ] Con un juego en **pantalla completa exclusiva**: Mirilla muestra el aviso en la pantalla de Preparar.
- [ ] Atajos globales con el juego en foco: `Ctrl+Alt+R/P/T/V/C/M/F` y `Ctrl+Shift+1/2/3` (también probar con teclado de España y latinoamericano por AltGr).
- [ ] Juegos con **anti-trampas** (probar al menos uno por familia usada por la audiencia).
  - [x] Vanguard: Valorant, 15 minutos transmitiendo a Twitch en 1080p60 con una AMD integrada, sin trabas en el juego (25/12/2026).
  - [x] Call of Duty, que usa otro anti-trampas, en ventana y en pantalla completa (26/12/2026).
- [ ] La **cámara** sigue en movimiento toda la sesión con un juego adelante. En la prueba de Valorant quedó congelada, sin aviso.

## 3. Chat y alertas de Twitch

- [x] Registrar Mirilla en Twitch como app pública (sin secreto). Su `Client ID` está en `src/twitch.rs`.
- [ ] Tocar **Conectar** en Ajustes › Transmisión, aceptar en Twitch y confirmar que los tokens se guardan cifrados (DPAPI) en `%APPDATA%\mirilla\settings.json`.
- [x] Conectar una cuenta real, ver el chat y enterarse de los mensajes nuevos mientras se juega (25/12/2026).
- [ ] Confirmar recepción de `channel.chat.notification` (sub, gift sub, raid) y `channel.follow`.
- [ ] Confirmar reconexión automática ante corte de red y `session_reconnect`.
- [ ] Conectar la cuenta en vivo, desde el chat vacío de la ventanita.
- [ ] Quitar el permiso desde la cuenta de Twitch y confirmar que Mirilla avisa y ofrece conectar de nuevo.
- [ ] Confirmar que en chat compartido no salgan alertas del otro canal.

## 4. Rendimiento y codificadores

- [ ] Medir fps del juego con y sin Mirilla (720p30 en PC modesta de 8 GB sin GPU dedicada).
- [ ] Comparar fps con `high_priority_recording` apagado vs encendido antes de decidir si queda activado de fábrica.
- [ ] Probar cambio dinámico de bitrate (`CODECAPI_AVEncCommonMeanBitRate`) en NVIDIA (NVENC), AMD (AMF) e Intel (Quick Sync).
- [ ] Probar lectura de contadores PDH `\GPU Engine(*)\Utilization Percentage` en las tres marcas de GPU.
- [ ] Verificar que la vista previa realmente deja de componer fotogramas en modo tirita y vuelve al agrandar.

## 5. Firma y publicación

- [ ] Firmar `mirilla.exe` y el instalador `mirilla-<version>-windows-x64.msi`.
- [ ] Verificar `installer/check-runtime.ps1` (sin dependencia de `VCRUNTIME140.dll`).
- [ ] Confirmar que la maqueta en GitHub Pages sigue al día con la versión final.
- [x] Cada push a `main` publica una versión ([cómo](../CONTRIBUTING.md#ramas-y-versiones)).
