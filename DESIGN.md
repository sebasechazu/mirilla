---
name: Mirilla
description: Guía visual de Mirilla. Los valores salen de docs/maqueta.html y están en src/app/theme.rs.
# El tema Bolita, el de fábrica. Los otros cuatro están en docs/maqueta.html.
colors:
  back: "#211650"
  field: "#100B34"
  card: "#140D33"
  menu: "#241352"
  raised: "#33246F"
  lit: "#5531A6"
  line: "#49378F"
  border: "#7D63C8"
  frame: "#9A70EA"
  brand: "#E8359A"
  title: "#C0F7FF"
  text: "#F4FFFF"
  text-secondary: "#C3B2EE"
  ink: "#0D0726"
  accent: "#7BE3F8"
  warn: "#FFC96B"
  live: "#D9142F"
  error: "#FF8F80"
  ok: "#5FCF9B"
  twitch: "#C9B6FF"
typography:
  title: { fontFamily: "Jersey 15", fontSize: "27px" }
  heading: { fontFamily: "Segoe UI Bold", fontSize: "18px" }
  body: { fontFamily: "Segoe UI", fontSize: "17px" }
  button: { fontFamily: "Segoe UI", fontSize: "16px" }
  note: { fontFamily: "Segoe UI", fontSize: "15px" }
rounded:
  field: "10px"
  button: "12px"
  card: "16px"
  pill: "22px"
spacing:
  control: "44px"
  gap: "8px"
---

# Diseño de la interfaz

El programa se tiene que ver como la [maqueta](https://sebasechazu.github.io/mirilla/maqueta.html), que es la
referencia: si algo no coincide, se corrige el programa, no la maqueta. Qué hace cada pantalla está en
[PRODUCT.md](PRODUCT.md).

## Dónde está cada cosa

| Archivo | Qué dibuja |
| --- | --- |
| `src/app/theme.rs` | Colores, letra y medidas |
| `src/app/icons.rs` | Los íconos y el logo |
| `src/app/widgets.rs` | Botones, casillas, listas, campos, deslizadores y ventanas chicas |
| `src/app/main_ui.rs` | La pantalla grande |
| `src/app/scene_ui.rs` y `audio_ui.rs` | Escenas, fuentes y audio |
| `src/app/settings_ui.rs` y `output_ui.rs` | Los Ajustes |
| `src/app/overlay_ui.rs` | La ventanita |
| `src/app/captura.rs` | Las imágenes de prueba |

## Colores

Cinco temas, con los mismos nombres de color en `theme::Palette`: Bolita, Arcade, Portátil, Atardecer y Consola clara (el
único claro). Cada pantalla pide el color a `theme::colors()`; no se escriben colores sueltos.

- **`back` y `card`:** alrededor de la pantalla grande, y el fondo de la pantalla grande, la ventanita y los Ajustes.
- **`accent`:** lo elegido y el foco. Arriba lleva texto `ink`.
- **`frame`:** el borde de cada ventana. **`brand`:** la sombra del nombre. **`title`:** los títulos.
- **`warn`:** los avisos. **`error`:** los errores; sobre una fila elegida, `error_ink`, que se lee en los cinco temas.
- **`live` #D9142F:** empezar a transmitir, y lo que se graba o está en vivo. El mismo en los cinco.
- **`raised` y `lit`:** la fila elegida, los botones de la ventanita y lo que está bajo el puntero.
- **`text-faint`:** solo lo apagado, nunca algo que haya que leer.

Las escenas que vienen hechas, las alertas y el chat en pantalla usan siempre los colores de Bolita.

Cada estado se lee por forma, texto y color, nunca solo por el color.

## Letra

Los títulos (el nombre, los de cada tarjeta y cada ventana) van en píxeles, con Jersey 15, incluida en el programa
(`theme::title_font`). Todo lo demás es Segoe UI, común y negrita, leídas de Windows; si faltan, se usan las que trae
`egui`. La negrita es otra familia (`theme::bold_font`), porque `egui` no la saca de la común.

## La mascota y el ícono

Bolita, dibujada en 32×32 puntos (`docs/images/bolita-apagada.png` y `bolita-prendida.png`). `assets/icon.png` y
`icon-live.png` son esos dibujos agrandados ocho veces. La luz roja está prendida al grabar o transmitir; en la bandeja,
transmitir suma una barra roja abajo.

## Medidas

- Los números de la maqueta valen tal cual, en puntos: un control mide 44 de alto.
- La pantalla grande se achica o agranda entera según la ventana (`main_ui::main_scale`), de 0,7 a 1,25. A 1201×753
  mide lo mismo que en la maqueta. El mínimo es 900×620.
- `theme::dress` pasa esas medidas a los controles de `egui`; lo dibujado a mano las lee con `theme::scale`.
- La ventanita se mide en píxeles enteros, para que los bordes y los íconos salgan nítidos.

## Componentes

- **Botones:** borde fino y esquinas de 12. El principal va en `accent`, o rojo para transmitir y terminar. «Silenciar» es
  redondeado del todo.
- **Listas para elegir:** fondo `field`, borde fino y una flecha. La escena y la transición van una debajo de la otra, del
  mismo ancho y de 34 de alto.
- **Botones de ícono:** 44×44, sin borde. Los de «+» llevan borde.
- **Casillas:** en `accent` con una tilde oscura.
- **Deslizadores:** riel lleno en `accent` hasta la manija. Se mueven arrastrando la manija.
- **Fila de fuente:** transparente; la elegida, con fondo `raised`, borde `accent` y negrita.
- **Vista previa:** la fuente elegida lleva un contorno `accent` punteado y manijas blancas.
- **Ventanas chicas** (propiedades, filtros, estadísticas): el mismo marco que los Ajustes, más apretadas.
- **Ajustes:** las seis páginas a la izquierda, y lo técnico plegado en «Avanzado». Se guardan al cerrar.
- **La ventanita:** la tirita de 44 de alto y, abajo o arriba, los controles y el chat. Cada parte se abre por separado.
  Los controles se cierran solos, y toda la ventanita es translúcida. En el chat, el nombre va en el color de Twitch y el
  mensaje abajo, con aire entre uno y otro.
  Sin cuenta de Twitch, el chat muestra solo el botón para conectarla.

## Reglas para no romperla

- Todo texto nuevo pasa por `tr!`, en español rioplatense y en inglés.
- Los íconos se dibujan con `egui::Painter`, no con símbolos de una letra. Un símbolo que sí se escriba tiene que
  existir en la letra: lo revisa `every_symbol_in_the_window_has_a_glyph`.
- Sin degradados, brillos, emojis ni animaciones decorativas. La campanita es lo único que se mueve, y no lo hace si
  Windows tiene las animaciones apagadas.
- Nada se redibuja sin motivo: la ventanita, una vez por segundo.

## Comparar con la maqueta

Las pruebas dibujan las pantallas con datos de ejemplo, sin placa de video, y las guardan como imágenes:

```powershell
$env:MIRILLA_SHOTS = "$PWD\capturas"
cargo test captura
```

En cada pull request, la CI las sube como `mirilla-capturas`.
