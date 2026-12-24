# Producto

Qué es Mirilla. Lo que se va decidiendo y lo que falta definir está en [cambios.md](cambios.md).

## Qué es

Un programa de Windows para grabar y transmitir juegos con un solo monitor. Muestra los controles y
el chat en una ventanita flotante que ve quien juega y no ve el público.

El nombre viene de ahí: por la mirilla ves vos, y del otro lado no te ven.

## Identidad

- **Ícono:** [un ojo con la pupila roja de REC](docs/images/mirilla-icono.svg).
- **Colores:** verde azulado oscuro `#0f3b40`, amarillo `#ffd35c` y rojo `#e5484d` para lo que se graba o está en vivo.

Por ahora están en la maqueta y el README. El programa sigue con el ícono y los colores de RustKam.

## El chat

Es solo para leer. Se puede colapsar, y en ese caso una campanita sin sonido muestra cuántos mensajes nuevos
entraron y se mueve con cada uno.

Lo que dice la documentación oficial, leída el 24/12/2026. Todavía no se probó nada.

| | Twitch | YouTube |
| --- | --- | --- |
| Cómo se lee | Con la cuenta conectada, permiso `user:read:chat` y [EventSub por WebSocket](https://dev.twitch.tv/docs/chat/authenticating/) | `liveChatMessages.streamList`, que manda los mensajes sin consultar a cada rato |
| Costo | Sin revisar | [5 unidades](https://developers.google.com/youtube/data/determine_quota_cost) por llamada |

YouTube da por defecto 10.000 unidades por día a cada proyecto registrado en Google, no a cada usuario.
La documentación no aclara cómo se cuenta entre varios usuarios de la misma app, pero todo indica que lo
comparten. Si Mirilla la usa mucha gente, ese cupo puede quedar corto. Para ampliarlo, Google pide una
[auditoría](https://developers.google.com/youtube/data/guides/quota_and_compliance_audits).

## Etapas propuestas

1. **Identidad** propia en el programa.
2. **Simplificar:** sacar lo que no va.
3. **La ventanita.**

El programa todavía no empezó a cambiar.

## Límites conocidos

- Ocultar una ventana de la captura necesita Windows 10 versión 2004 o más nuevo, y Windows no lo
  garantiza como protección.
- Hoy se puede ocultar la ventana principal, solo mientras se graba o se transmite. Esa ventana mide
  como mínimo 900×620, demasiado para flotar sobre un juego.
