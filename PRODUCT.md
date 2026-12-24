# Producto

Qué es Mirilla, qué está decidido y qué falta definir. Es la referencia para decidir qué entra y qué
no.

## Qué es

Un programa de Windows para grabar y transmitir juegos con un solo monitor. Muestra los controles y
el chat en una ventanita flotante que ve quien juega y no ve el público.

El nombre viene de ahí: por la mirilla ves vos, y del otro lado no te ven.

## Decidido

- **Nombre:** Mirilla.
- **Identidad propia:** deja de ser una copia de RustKam.
- **La ventanita:** estado de la grabación, controles y chat. Sin cámara.
- **Quién la ve:** solo quien juega. No sale en la grabación ni en la transmisión.
- **El chat:** sale solo de Twitch y YouTube.
- **Se sacan:** TikTok LIVE, el celular como fuente y el código de Linux.

## Por definir

- El diseño final de la ventanita. La [maqueta](https://sebasechazu.github.io/mirilla/) es una
  propuesta para conversar.
- Si para transmitir también quedan solo Twitch y YouTube. Se interpreta que sí, pero falta
  confirmarlo. En ese caso se sacan también Kick y Facebook Live, y hay que decidir si queda el
  servidor personalizado.
- Si el chat es solo para leer o también para responder.
- Cómo se conecta el chat (ver [El chat](#el-chat)). El programa de hoy no tiene uno propio.
- Qué pasa si Windows no puede ocultar la ventanita. La propuesta es avisar.
- Qué otras partes heredadas se quedan: escenas, fuentes de navegador, buscador de tipografías,
  mejora de resolución y los 12 idiomas.
- El ícono y los colores propios.
- El nombre del ejecutable, el instalador y la carpeta de datos.

## El chat

Lo que dice la documentación oficial, leída el 24/12/2026. Todavía no se probó nada.

| | Twitch | YouTube |
| --- | --- | --- |
| Leer | Con la cuenta conectada, permiso `user:read:chat` y [EventSub por WebSocket](https://dev.twitch.tv/docs/chat/authenticating/) | `liveChatMessages.streamList`, que manda los mensajes sin consultar a cada rato |
| Responder | Otro permiso, `user:write:chat` | `liveChatMessages.insert` |
| Costo | Sin revisar | [5 unidades](https://developers.google.com/youtube/data/determine_quota_cost) por llamada para leer y 20 para responder |

YouTube da por defecto 10.000 unidades por día a cada proyecto registrado en Google, no a cada usuario.
La documentación no aclara cómo se cuenta entre varios usuarios de la misma app, pero todo indica que lo
comparten. Si Mirilla la usa mucha gente, ese cupo puede quedar corto. Para ampliarlo, Google pide una
[auditoría](https://developers.google.com/youtube/data/guides/quota_and_compliance_audits).

## Etapas propuestas

1. **Identidad:** nombre, ícono, textos, instalador, carpeta de datos y actualizaciones.
2. **Simplificar:** sacar lo que ya está decidido.
3. **La ventanita:** chica, siempre visible y oculta para el público.

El programa todavía no empezó a cambiar.

## Límites conocidos

- Ocultar una ventana de la captura necesita Windows 10 versión 2004 o más nuevo, y Windows no lo
  garantiza como protección.
- Hoy se puede ocultar la ventana principal, solo mientras se graba o se transmite. Esa ventana mide
  como mínimo 900×620, demasiado para flotar sobre un juego.
