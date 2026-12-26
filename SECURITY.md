# Seguridad

## Avisar de una vulnerabilidad

No cuentes los detalles en un issue público. Mandalos con
[este formulario privado](https://github.com/sebasechazu/mirilla/security/advisories/new), que solo ve quien mantiene el
proyecto.

Ahí contá el commit que usaste, tu versión de Windows, los pasos y qué podría lograr un atacante. El
proyecto se mantiene en ratos libres, así que no hay un plazo prometido para la respuesta.

Si el problema está en código compartido con [RustKam](https://github.com/IbnkbarProject/RustKam),
conviene avisar también a sus autores.

## Qué versión recibe arreglos

La última que esté en [Releases](https://github.com/sebasechazu/mirilla/releases). Los arreglos entran primero en la rama
`main` y salen con la versión siguiente.

## Qué hace el programa hoy

Es una aplicación de escritorio para Windows (10 2004+ o Windows 11, x64) que corre con los permisos
de quien la abre.

**Archivos.** La configuración está en `%APPDATA%\mirilla\settings.json`, o en un `settings.json` al
lado del ejecutable (modo portable). Las claves de transmisión y los tokens de Twitch se guardan
cifrados con Windows DPAPI para ese usuario, y se omiten al usar *Exportar ajustes*. Al abrir,
repara la última grabación si quedó cortada: lee y reescribe ese archivo, y puede acortarlo.

**Red.**

- **Transmisión:** se conecta por RTMP o RTMPS a Twitch o YouTube (según lo que configures).
- **Chat y alertas de Twitch:** si conectás tu cuenta de Twitch, usa OAuth 2.0 Device Code
  (`https://id.twitch.tv`) y EventSub WebSocket (`wss://eventsub.wss.twitch.tv/ws`) sobre TLS
  (SChannel de Windows), en modo solo lectura.
- **Actualizaciones:** consulta en GitHub las versiones de Mirilla (`sebasechazu/mirilla`). Al
  iniciar viene apagado. Una copia instalada puede descargar y ejecutar el instalador de Mirilla,
  solo si se lo pedís y después de comprobar su SHA-256.
- **Control local (Stream Deck):** viene apagado de fábrica. Si lo activás en **Ajustes › General**,
  Mirilla abre un *named pipe* local (`\\.\pipe\mirilla-control`) con `PIPE_REJECT_REMOTE_CLIENTS`
  para recibir comandos básicos (grabar, transmitir, micrófono, escenas, repetición) y publicar su
  estado en JSON. No abre ningún puerto de red ni acepta conexiones desde el navegador.

## Ocultar una ventana no es una protección

Mirilla oculta ventanas de la captura con una función de Windows (`SetWindowDisplayAffinity`).
Microsoft
[aclara](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowdisplayaffinity)
que no garantiza proteger el contenido. No pongas ahí nada que sería grave que se vea.

## Qué cuenta como vulnerabilidad

- Un `settings.json` o un MP4 preparado que cause corrupción de memoria o ejecute código.
- Grabar o transmitir algo distinto de lo elegido, o seguir haciéndolo después de detenerlo.
- Escribir grabaciones o ajustes fuera de las carpetas configuradas.
- Que las claves de transmisión o los tokens de Twitch lleguen a otro servicio o se exporten sin
  limpiar.

No cuentan los ataques de quien ya puede ejecutar programas con tu usuario, que las grabaciones no
estén cifradas, ni los errores de Windows, las placas de video u otras bibliotecas, salvo que el
programa las use mal.

## Auditoría

El código no fue auditado. Según los autores de RustKam, buena parte se escribió con ayuda de una IA y
no tuvo una revisión independiente. Usa `unsafe` para llamar a funciones de Windows, casi siempre en
`src/win/`. En cada push a `main` y en cada pull request, GitHub corre las pruebas y Clippy. La
reparación de grabaciones (`src/mp4.rs`) se puede probar con cargo-fuzz (`fuzz/`).
