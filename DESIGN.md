---
name: Mirilla
description: El diseño de la interfaz actual, heredado de RustKam. Los colores propios de Mirilla están en PRODUCT.md y todavía no se aplicaron.
colors:
  void: "#1E1F22"
  base: "#26272C"
  surface: "#2C2D31"
  raised: "#33343A"
  overlay: "#3B3D45"
  selected: "#3B3E48"
  hairline: "#43454E"
  hairline-strong: "#555863"
  text: "#F2F3F5"
  text-secondary: "#B5BAC1"
  text-faint: "#80848E"
  primary-fill: "#3175C5"
  primary-hover: "#4289DB"
  primary-pressed: "#2762A8"
  on-fill: "#FFFFFF"
  slate-blue: "#4782D6"
  slate-blue-bright: "#639AF0"
  slate-blue-wash: "#2E3A4D"
  tally-red: "#C93B46"
  tally-red-hover: "#DA4A55"
  tally-red-pressed: "#A82E38"
  tally-red-bright: "#ED5E68"
  tally-red-wash: "#47262B"
  caution-amber: "#E5B021"
  caution-amber-wash: "#463A1D"
  meter-green: "#43B581"
  meter-green-dim: "#243D31"
  meter-amber-dim: "#463A1D"
  meter-red-dim: "#47262B"
typography:
  heading:
    fontFamily: "Ubuntu-Light (egui proportional default), system CJK fallback"
    fontSize: "16px"
    fontWeight: 400
    lineHeight: 1.25
  title:
    fontFamily: "Ubuntu-Light (egui proportional default), system CJK fallback"
    fontSize: "12.5px"
    fontWeight: 400
    lineHeight: 1.2
    letterSpacing: "0.02em"
  body:
    fontFamily: "Ubuntu-Light (egui proportional default), system CJK fallback"
    fontSize: "12.5px"
    fontWeight: 400
    lineHeight: 1.3
  label:
    fontFamily: "Ubuntu-Light (egui proportional default), system CJK fallback"
    fontSize: "10.5px"
    fontWeight: 400
    lineHeight: 1.2
  telemetry:
    fontFamily: "Hack (egui monospace default)"
    fontSize: "11.5px"
    fontWeight: 400
    lineHeight: 1.2
rounded:
  none: "0px"
  xs: "2px"
  sm: "4px"
  md: "6px"
  pill: "9px"
spacing:
  hair: "2px"
  xs: "4px"
  sm: "6px"
  md: "8px"
  lg: "12px"
  xl: "16px"
components:
  button-primary:
    backgroundColor: "{colors.primary-fill}"
    textColor: "{colors.on-fill}"
    rounded: "{rounded.sm}"
    height: "34px"
  button-primary-live:
    backgroundColor: "{colors.tally-red}"
    textColor: "{colors.on-fill}"
    rounded: "{rounded.sm}"
    height: "34px"
  button-secondary:
    backgroundColor: "{colors.raised}"
    textColor: "{colors.text}"
    rounded: "{rounded.sm}"
    height: "28px"
  button-utility:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.text-secondary}"
    rounded: "{rounded.sm}"
    height: "24px"
  dock-header:
    backgroundColor: "{colors.raised}"
    textColor: "{colors.text-secondary}"
    typography: "{typography.title}"
    height: "24px"
    padding: "0px 8px"
  list-row:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.text}"
    rounded: "{rounded.xs}"
    height: "26px"
  list-row-selected:
    backgroundColor: "{colors.selected}"
    textColor: "{colors.text}"
    rounded: "{rounded.xs}"
    height: "26px"
  tally-pill-live:
    backgroundColor: "{colors.tally-red}"
    textColor: "{colors.text}"
    typography: "{typography.telemetry}"
    rounded: "{rounded.pill}"
    height: "18px"
  tally-pill-standby:
    backgroundColor: "{colors.raised}"
    textColor: "{colors.text-secondary}"
    typography: "{typography.telemetry}"
    rounded: "{rounded.pill}"
    height: "18px"
  input-field:
    backgroundColor: "{colors.base}"
    textColor: "{colors.text}"
    rounded: "{rounded.sm}"
    height: "24px"
  settings-nav-item-active:
    backgroundColor: "{colors.selected}"
    textColor: "{colors.text}"
    rounded: "{rounded.xs}"
    height: "28px"
---

# Diseño de la interfaz

Esto describe la interfaz que el programa tiene hoy, heredada de RustKam. No es la identidad visual de
Mirilla: el ícono y los colores propios ya están elegidos ([PRODUCT.md](PRODUCT.md#identidad)) y falta
pasarlos al programa. La ventanita flotante tampoco está acá:
por ahora solo existe como [maqueta](https://sebasechazu.github.io/mirilla/).

Los valores salen de `src/app/theme.rs`. Si este documento y el código no coinciden, vale el código.

## Idea general

Una sala de control en una sola ventana: superficies gris carbón mate, separadas por líneas de 1 px, para
que la vista previa y las luces de estado sean lo que más se ve. La distribución es la de OBS: vista previa
en el centro; Escenas, Fuentes, Mezclador de audio y Controles abajo; barra de estado al pie.

- Un azul para la acción principal y otro, más suave, para lo seleccionado o enfocado.
- El rojo es para lo que sale al aire, la saturación de audio, el silencio y los errores.
- Cada estado se lee por forma, texto y color, nunca solo por el color.
- Los íconos se dibujan con `egui::Painter`, con trazo de 1,5 px.

## Colores

**Acción principal**

- `primary-fill` #3175C5 (hover #4289DB, presionado #2762A8): Iniciar transmisión, Aceptar.
- `on-fill` #FFFFFF: texto e íconos sobre el azul principal y el rojo.

**Selección y foco**

- `slate-blue` #4782D6: barra de la fila elegida, deslizadores, capa elegida, foco. No para texto chico.
- `slate-blue-bright` #639AF0: textos e insignias chicas (FX, MON, codificador) y enlaces.
- `slate-blue-wash` #2E3A4D: texto seleccionado y opción elegida en una lista desplegable.
- `selected` #3B3E48: fondo de la fila elegida, siempre junto con la barra azul.

**Estado**

- `tally-red` #C93B46 (hover #DA4A55, presionado #A82E38): LIVE, REC y el borde de la vista previa al aire.
- `tally-red-bright` #ED5E68: punto de REC, errores y zona de saturación del medidor.
- `tally-red-wash` #47262B: fondo del botón de silencio activo.
- `caution-amber` #E5B021 y `caution-amber-wash` #463A1D: reconexión, cuadros perdidos, poco disco, pausa.
- `meter-green` #43B581 (tenue #243D31): medidor de audio y conexión sana. Nunca en botones.

**Superficies y texto**

- `void` #1E1F22: detrás de la vista previa y entre paneles.
- `base` #26272C: menú, barra de estado y campos de texto.
- `surface` #2C2D31: cuerpo de paneles y diálogos.
- `raised` #33343A: encabezados de panel y botones secundarios.
- `overlay` #3B3D45: hover.
- `hairline` #43454E y `hairline-strong` #555863: líneas de 1 px, y las mismas bajo el puntero.
- `text` #F2F3F5, `text-secondary` #B5BAC1, `text-faint` #80848E: este último, solo para lo no esencial.

## Tipografía

Las que trae `egui`: Ubuntu-Light para los textos y Hack para los números, con las tipografías del sistema
para chino y japonés. No se incluye ninguna otra.

- **Encabezado:** 16 px, uno por diálogo.
- **Título y cuerpo:** 12,5 px.
- **Etiqueta:** 10,5 px, en la barra de estado y las notas.
- **Números que cambian:** Hack de 11,5 px, con ancho fijo para que no bailen.

## Distribución

- Medidas de 2, 4, 6, 8, 12 y 16 px.
- Los paneles de abajo miden 256 px de alto. De ancho, 19 %, 24 %, 31 % y 26 %.
- Tienen que entrar en una ventana de 900×620, en los 12 idiomas y sin cortar textos.
- Debajo de la vista previa hay una franja de 20 px con tamaño, fps, zoom y estado.
- La ventana de Ajustes tiene ancho fijo, con las secciones a la izquierda.

## Formas y profundidad

- Los paneles no tienen sombra: se separan por tono y líneas. Solo las ventanas flotantes y los menús llevan
  una sombra suave.
- Esquinas: 0 en la vista previa, 2 px en filas, 4 px en botones, campos y paneles, 6 px en diálogos, 9 px
  en las etiquetas de estado.
- La fila elegida lleva una barra de 3 px a la izquierda.

## Componentes

- **Panel:** cuerpo `surface`, borde fino y encabezado `raised` de 24 px.
- **Fila de lista:** transparente en reposo, `raised` al pasar el puntero, `selected` con barra azul al
  elegirla. Una capa oculta se ve con texto `text-faint`.
- **Botones de Controles:** principal de 34 px, secundarios de 28 px y utilitarios de 24 px. El principal
  pasa a rojo al transmitir. El color se pone con `theme::toned`, no con `Button::fill`.
- **Etiqueta de estado:** 18 px. En espera, un anillo vacío. Al aire o grabando, roja con punto y tiempo. En
  pausa o reconectando, ámbar. Nunca parpadea.
- **Vista previa:** borde rojo de 2 px al aire. La capa elegida lleva contorno azul y 8 manijas.
- **Canal de audio:** nombre, insignias y dB arriba; medidor estéreo con marcas en −20 y −9 dB; deslizador,
  silencio y filtros abajo.
- **Barra de estado:** 24 px. Mensajes a la izquierda; a la derecha, datos en lugares de ancho fijo.
- **Campos y listas:** fondo `base`, borde fino que pasa a azul con el foco.

## Reglas para no romperla

- Todo texto nuevo pasa por `tr!` y se traduce en las tablas de `src/i18n/` en el mismo commit.
- Todo símbolo nuevo tiene que existir en la tipografía: lo revisa la prueba
  `every_symbol_in_the_window_has_a_glyph`.
- Los títulos de los paneles no se pasan a mayúsculas: hay pruebas que comparan el texto exacto.
- Sin degradados, brillos, emojis ni animaciones decorativas.
- Probar en 900×620 y en 1280×720, con los idiomas más largos (alemán, ruso y polaco) y con chino y japonés.
