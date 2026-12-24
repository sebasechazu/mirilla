# Seguridad

## Avisar de una vulnerabilidad

No cuentes los detalles en un issue público. Abrí un
[issue](https://github.com/sebasechazu/mirilla/issues/new) que diga solo que encontraste un problema
de seguridad y pedí un contacto privado. Los detalles van después, por ese medio.

Ahí contá el commit que usaste, tu versión de Windows, los pasos y qué podría lograr un atacante. El
proyecto se mantiene en ratos libres, así que no hay un plazo prometido para la respuesta.

Si el problema también está en [RustKam](https://github.com/IbnkbarProject/RustKam), conviene avisar
también a sus autores: hoy el código es el mismo.

## Qué versión recibe arreglos

Mirilla todavía no publicó versiones. Los arreglos van a la rama `main`.

## Qué hace el programa hoy

Es una aplicación de escritorio para Windows que corre con los permisos de quien la abre. Todavía usa
los nombres de RustKam.

**Archivos.** La configuración está en `%APPDATA%\rustkam\settings.json`, o en un `settings.json` al
lado del ejecutable. Las claves de transmisión se guardan cifradas con Windows DPAPI para ese
usuario. Si no hay configuración, la primera vez copia la de `%APPDATA%\obs-lite`, sin modificarla.
Al abrir, repara la última grabación si quedó cortada: lee y reescribe ese archivo, y puede
acortarlo.

**Red.**

- **Transmisión:** se conecta por RTMP o RTMPS a los servidores que configures.
- **Actualizaciones:** consulta en GitHub las versiones de RustKam, no las de Mirilla. Al iniciar
  viene apagado. Una copia instalada puede descargar y ejecutar el instalador de RustKam, solo si se
  lo pedís y después de comprobar su SHA-256.
- **Tipografías:** descarga el catálogo y las fuentes elegidas, solo si abrís ese buscador.
- **Fuentes de navegador y TikTok LIVE:** abren Microsoft Edge con perfiles propios dentro de
  `%APPDATA%\rustkam`. El de TikTok guarda tu sesión.
- **Celular como fuente:** al activarlo, recibe video de la red local por el puerto 1935, con una
  clave. La clave inicial es siempre la misma, así que conviene generar una al azar. También puede
  descargar scrcpy desde GitHub, si se lo pedís.
- **Mejora de resolución:** ejecuta el `ffmpeg.exe` que vos indiques.

TikTok LIVE, el celular, el buscador de tipografías y la mejora de resolución se van a sacar.

## Ocultar una ventana no es una protección

Mirilla oculta ventanas de la captura con una función de Windows. Microsoft
[aclara](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowdisplayaffinity)
que no garantiza proteger el contenido. No pongas ahí nada que sería grave que se vea.

## Qué cuenta como vulnerabilidad

- Un `settings.json`, un perfil o un MP4 preparado que cause corrupción de memoria o ejecute código.
- Grabar o transmitir algo distinto de lo elegido, o seguir haciéndolo después de detenerlo.
- Escribir grabaciones o ajustes fuera de las carpetas configuradas.
- Que las claves de transmisión o la sesión de TikTok lleguen a otro servicio.

No cuentan los ataques de quien ya puede ejecutar programas con tu usuario, que las grabaciones no
estén cifradas, ni los errores de Windows, Edge, las placas de video, FFmpeg u otras bibliotecas,
salvo que el programa las use mal.

## Auditoría

El código no fue auditado. Según los autores de RustKam, buena parte se escribió con ayuda de una IA y
no tuvo una revisión independiente. Usa `unsafe` para llamar a funciones de Windows, casi siempre en
`src/win/`. En cada push a `main` y en cada pull request, GitHub corre las pruebas y Clippy. La
reparación de grabaciones (`src/mp4.rs`) se puede probar con cargo-fuzz (`fuzz/`).
