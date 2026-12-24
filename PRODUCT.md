# Producto

Qué es Mirilla. Lo que se va decidiendo y lo que falta definir está en [cambios.md](cambios.md).

## Qué es

Un programa de Windows para grabar y transmitir juegos con un solo monitor. Muestra los controles y
el chat en una ventanita flotante que ve quien juega y no ve el público.

Es para que la baje cualquiera. Pide Windows 10 versión 2004 o más nuevo, o Windows 11.

El nombre viene de ahí: por la mirilla ves vos, y del otro lado no te ven.

## Los dos momentos

1. **Preparar:** una pantalla grande con vista previa. Ahí se acomodan el juego, la cámara y las demás fuentes, y se
   elige la configuración de la transmisión.
2. **En vivo o grabando:** al empezar, esa pantalla se transforma sola en la ventanita. Al terminar, vuelve la
   pantalla grande.

Un botón en la ventanita vuelve a la pantalla grande sin cortar la transmisión ni la grabación, y
desde ahí se vuelve a la ventanita. En vivo, el público no ve ninguna de las dos.

La cámara puede salir en la transmisión como una fuente más. La ventanita no la muestra.

Al grabar sin transmitir, la ventanita va sin el estado de en vivo ni el chat.

## Identidad

- **Ícono:** [un ojo con la pupila roja de REC](docs/images/mirilla-icono.svg).
- **Colores:** verde azulado oscuro `#0f3b40`, amarillo `#ffd35c` y rojo `#e5484d` para lo que se graba o está en vivo.

Por ahora están en la maqueta y el README. El programa sigue con el ícono y los colores de RustKam.

## El chat

Es solo para leer. Se puede colapsar, y en ese caso una campanita sin sonido muestra cuántos mensajes nuevos
entraron y se mueve con cada uno.

### Cómo se conecta

**Decidido:** el chat arranca por Twitch y el de YouTube se suma después. Transmitir a YouTube no cambia.

El motivo es que Mirilla es para que la baje cualquiera, y el cupo de YouTube es para todo el programa.

**Recomendación para YouTube, por definir:** sumarlo por la vía oficial y con la cuenta de cada
usuario, y no ofrecerlo a todos hasta que Google dé más cupo. Si no lo da, queda mostrar la página de chat
del propio YouTube, sin contador.

Lo que sigue se leyó en la documentación oficial el 24/12/2026. No se probó nada.

| | Twitch | YouTube |
| --- | --- | --- |
| Quién inicia sesión | El usuario, con el permiso `user:read:chat` | Un chat público se lee [con una clave o con la cuenta](https://developers.google.com/youtube/v3/live/docs/liveChatMessages/streamList); uno privado o para miembros, solo con la cuenta |
| Cómo llegan los mensajes | Por una [conexión que queda abierta](https://dev.twitch.tv/docs/eventsub/handling-websocket-events/) | Por una conexión que YouTube cierra a los 10 segundos, más o menos, y hay que reabrir |
| Límite | [Por usuario](https://dev.twitch.tv/docs/eventsub/manage-subscriptions/): que la use más gente no lo gasta | [10.000 unidades por día](https://developers.google.com/youtube/v3/determine_quota_cost) para todo el programa, a 5 por pedido |
| Clave secreta | [No hace falta](https://dev.twitch.tv/docs/authentication/getting-tokens-oauth/) en un programa registrado como público | Google avisa que un programa de escritorio [no puede guardar secretos](https://developers.google.com/youtube/data/live/guides/auth/installed-apps) |

#### Para cuánta gente alcanza YouTube

Es una estimación: supone que cada pedido y cada reapertura cuestan 5 unidades. La documentación no aclara
cómo se cobra una conexión abierta.

| Cada cuánto llegan mensajes | Horas de chat por día, sumando a todos los usuarios |
| --- | --- |
| Al instante, reabriendo cada 10 segundos | Unas 5 y media |
| Cada 30 segundos | Unas 16 y media |
| Cada un minuto | Unas 33 |

Con mensajes cada 30 segundos son unas 8 personas que transmiten 2 horas.

#### Qué pide Google

- **Más cupo:** aprobar una [auditoría](https://developers.google.com/youtube/v3/guides/quota_and_compliance_audits)
  y mandar un formulario. No dicen cuánto tarda. Si la rechazan, se puede apelar.
- **Verificar el programa**, si pide un permiso sensible. Leer datos de la cuenta de YouTube casi seguro lo es,
  pero la documentación leída no lo dice. Piden una página de inicio en un dominio verificado, política de privacidad, un
  video y una explicación. Tarda [hasta 10 días](https://developers.google.com/identity/protocols/oauth2/production-readiness/sensitive-scope-verification).
- **Tope sin verificar:** [100 usuarios](https://support.google.com/cloud/answer/15549945) en toda la vida del
  proyecto. En modo de prueba, además, el permiso vence a los 7 días.
- **Un solo proyecto por programa:** las [políticas de YouTube](https://developers.google.com/youtube/terms/developer-policies)
  no dejan usar varios para juntar cupo.

#### Sin conectarse a la API

Mostrar en la ventanita la página de chat de cada plataforma no gasta cupo ni lleva claves. Los problemas:

- [YouTube](https://support.google.com/youtube/answer/2524549) y [Twitch](https://dev.twitch.tv/docs/embed/chat/)
  explican cómo ponerla en un sitio web. No dicen nada de un programa de escritorio.
- Para que la campanita cuente habría que sacar los mensajes de la página, y las políticas de YouTube
  prohíben extraer datos así.
- El chat se vería con el diseño de cada plataforma, no con el de Mirilla.

#### Las claves

- El identificador de Twitch [es público](https://dev.twitch.tv/docs/authentication/register-app) y puede estar en
  el repositorio. No se crea ningún secreto.
- YouTube prohíbe poner sus credenciales en proyectos de código abierto. Se guardarían en los secretos de
  GitHub y se agregarían recién al compilar. Aun así, quien abra el ejecutable las puede encontrar.
- El permiso de cada usuario se guarda cifrado en su propia computadora y nunca va al repositorio.

## Etapas propuestas

1. **Identidad** propia en el programa.
2. **Simplificar:** sacar lo que no va.
3. **La ventanita.**

El programa todavía no empezó a cambiar.

## Límites conocidos

- [Ocultar una ventana de la captura](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowdisplayaffinity)
  funciona desde Windows 10 versión 2004, y por eso ese es el mínimo. En uno anterior saldría un recuadro
  sin contenido en su lugar. Microsoft no lo garantiza como protección.
- El instalador y el programa todavía no revisan la versión de Windows.
- Hoy se puede ocultar la ventana principal, solo mientras se graba o se transmite. Esa ventana mide
  como mínimo 900×620, demasiado para flotar sobre un juego.
