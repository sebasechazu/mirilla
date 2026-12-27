// Dibuja los íconos del plugin y los guarda en com.sebasechazu.mirilla.sdPlugin/imgs.
//
// Los PNG ya están en el repositorio: esto se corre solo para cambiar un dibujo.
//   npm install --no-save @resvg/resvg-js
//   node scripts/iconos.mjs
//
// Medidas y colores de cada tipo: https://docs.elgato.com/streamdeck/sdk/references/manifest/
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { Resvg } from "@resvg/resvg-js";

const imgs = join(dirname(fileURLToPath(import.meta.url)), "../com.sebasechazu.mirilla.sdPlugin/imgs");

// Los colores de DESIGN.md.
const field = "#0f3b40";
const card = "#0b2226";
const faint = "#4f7d7f";
const text = "#f4f8f5";
const ink = "#1b2a22";
const accent = "#ffd35c";
const live = "#e5484d";

// Cada dibujo ocupa un cuadro de 24 × 24. `c` es el color, y `lleno`, si va relleno.
const dibujos = {
  ojo: (c, lleno) =>
    `<path d="M1.8 12Q12 1.6 22.2 12Q12 22.4 1.8 12Z" fill="none" stroke="${c}" stroke-width="2.2" stroke-linejoin="round"/>` +
    (lleno ? `<circle cx="12" cy="12" r="3.9" fill="${c}"/>` : `<circle cx="12" cy="12" r="2.9" fill="none" stroke="${c}" stroke-width="1.8"/>`),
  antena: (c, lleno) =>
    `<g fill="none" stroke="${c}" stroke-width="2.2" stroke-linecap="round">` +
    `<path d="M8.1 15.9a5.5 5.5 0 0 1 0-7.8M15.9 8.1a5.5 5.5 0 0 1 0 7.8M4.6 19.4a10.4 10.4 0 0 1 0-14.8M19.4 4.6a10.4 10.4 0 0 1 0 14.8"/></g>` +
    (lleno ? `<circle cx="12" cy="12" r="2.8" fill="${c}"/>` : `<circle cx="12" cy="12" r="2" fill="none" stroke="${c}" stroke-width="1.6"/>`),
  mic: (c) =>
    `<rect x="8.6" y="2" width="6.8" height="12" rx="3.4" fill="${c}"/>` +
    `<path d="M5 11.4a7 7 0 0 0 14 0M12 18.4V22" fill="none" stroke="${c}" stroke-width="2.2" stroke-linecap="round"/>`,
  escenas: (c, lleno) =>
    `<rect x="2.2" y="8.4" width="14.4" height="12" rx="2.4" fill="${lleno ? c : "none"}" stroke="${c}" stroke-width="2.2"/>` +
    `<path d="M7.4 3.6h11.8a2.6 2.6 0 0 1 2.6 2.6v9" fill="none" stroke="${c}" stroke-width="2.2" stroke-linecap="round"/>`,
  repeticion: (c) =>
    `<path d="M4.2 8.2A9 9 0 1 1 3 13" fill="none" stroke="${c}" stroke-width="2.2" stroke-linecap="round"/>` +
    `<path d="M3.4 3.4v5.4h5.4" fill="none" stroke="${c}" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/>` +
    `<path d="M10 8.6l5.8 3.7L10 16z" fill="${c}" stroke="${c}" stroke-width="1" stroke-linejoin="round"/>`,
  pausa: (c, lleno) =>
    ["4.6", "13.6"].map((x) => `<rect x="${x}" y="3.4" width="5.8" height="17.2" rx="1.8" fill="${lleno ? c : "none"}" stroke="${c}" stroke-width="2"/>`).join(""),
  camara: (c) =>
    `<path d="M2 8.4a2 2 0 0 1 2-2h3l1.9-2.9h6.2L17 6.4h3a2 2 0 0 1 2 2v9.8a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z" fill="none" stroke="${c}" stroke-width="2.2" stroke-linejoin="round"/>` +
    `<circle cx="12" cy="12.9" r="3.5" fill="${c}"/>`,
  ventanita: (c) =>
    `<path d="M10 19.6H4.4A2.4 2.4 0 0 1 2 17.2V6.4A2.4 2.4 0 0 1 4.4 4h15.2A2.4 2.4 0 0 1 22 6.4v4" fill="none" stroke="${c}" stroke-width="2.2" stroke-linecap="round"/>` +
    `<rect x="12.6" y="13.4" width="10.4" height="7.4" rx="1.8" fill="${c}"/>`,
  chat: (c) =>
    `<path d="M4.4 3.6h15.2A2.4 2.4 0 0 1 22 6v8.6a2.4 2.4 0 0 1-2.4 2.4H11l-5 4v-4H4.4A2.4 2.4 0 0 1 2 14.6V6a2.4 2.4 0 0 1 2.4-2.4z" fill="none" stroke="${c}" stroke-width="2.2" stroke-linejoin="round"/>` +
    `<path d="M7 8.4h10M7 12.2h6" stroke="${c}" stroke-width="2" stroke-linecap="round"/>`,
};
// La raya que tacha el micrófono, con un borde del color de atrás para que se separe del dibujo.
const raya = (c, atras) =>
  `<path d="M4 21L20 3" stroke="${atras}" stroke-width="5.4" stroke-linecap="round"/><path d="M4 21L20 3" stroke="${c}" stroke-width="2.4" stroke-linecap="round"/>`;

const en = (x, y, k, dibujo) => `<g transform="translate(${x} ${y}) scale(${k})">${dibujo}</g>`;
const svg = (lado, dibujo) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${lado} ${lado}" width="${lado}" height="${lado}">${dibujo}</svg>`;

// Un botón de 72 × 72: el dibujo arriba, y abajo lugar para el título que escribe Stream Deck.
const boton = (dibujo, panel = field) =>
  svg(72, `<rect width="72" height="72" fill="${card}"/><rect x="5" y="5" width="62" height="38" rx="9" fill="${panel}"/>${en(22, 10, 28 / 24, dibujo)}`);
const marca = (signo) =>
  `<circle cx="58" cy="13" r="10.5" fill="${card}"/><circle cx="58" cy="13" r="8.5" fill="${accent}"/>${signo}`;
const admiracion = `<path d="M58 8.4v5.2" stroke="${ink}" stroke-width="2.6" stroke-linecap="round"/><circle cx="58" cy="17.4" r="1.5" fill="${ink}"/>`;
const pregunta =
  `<path d="M55.4 10.9a2.7 2.7 0 1 1 4 2.4c-1 .5-1.4 1-1.4 1.7" fill="none" stroke="${ink}" stroke-width="2" stroke-linecap="round"/><circle cx="58" cy="18" r="1.3" fill="${ink}"/>`;
const conMarca = (dibujo, signo) => boton(dibujo, card).replace("</svg>", `${marca(signo)}</svg>`);

const guardar = (nombre, dibujo, lado) => {
  const archivo = join(imgs, `${nombre}.png`);
  mkdirSync(dirname(archivo), { recursive: true });
  writeFileSync(archivo, new Resvg(dibujo, { fitTo: { mode: "width", value: lado } }).render().asPng());
};
const dosTamanos = (nombre, dibujo, lado) => {
  guardar(nombre, dibujo, lado);
  guardar(`${nombre}@2x`, dibujo, lado * 2);
};

rmSync(imgs, { recursive: true, force: true });

// El ícono de Mirilla (docs/images/mirilla-icono.svg), en las preferencias de Stream Deck.
dosTamanos(
  "plugin",
  svg(
    256,
    `<rect width="256" height="256" rx="56" fill="${field}"/><path d="M28 128Q128 26 228 128Q128 230 28 128Z" fill="none" stroke="${accent}" stroke-width="20" stroke-linejoin="round"/>` +
      `<circle cx="128" cy="128" r="34" fill="${live}"/><circle cx="140" cy="116" r="9" fill="${text}"/>`,
  ),
  256,
);

// En la lista de acciones van en blanco y sin fondo.
dosTamanos("category", svg(24, dibujos.ojo("#ffffff", true)), 28);

// Cada acción lleva el nombre con el que termina su UUID:
//   record.png      el de la lista
//   record-0, -1    los dos estados: cambian la forma y el fondo, no solo el color
//   record-off      sin conexión; lo pone el plugin (`setImage`), en un solo tamaño, el grande
const acciones = {
  record: ["ojo", live, text],
  pause: ["pausa", accent, ink],
  stream: ["antena", live, text],
  mic: ["mic", accent, ink],
  scene: ["escenas", accent, ink],
  savereplay: ["repeticion"],
  screenshot: ["camara"],
  overlay: ["ventanita"],
  chat: ["chat"],
};
for (const [accion, [nombre, fondo, color]] of Object.entries(acciones)) {
  const dibujo = dibujos[nombre];
  dosTamanos(accion, svg(24, dibujo("#ffffff", true)), 20);
  dosTamanos(`${accion}-0`, boton(dibujo(accent, false)), 72);
  if (fondo) dosTamanos(`${accion}-1`, boton(dibujo(color, true) + (accion === "mic" ? raya(color, fondo) : ""), fondo), 72);
  guardar(`${accion}-off`, conMarca(dibujo(faint, false), admiracion), 144);
}
guardar("scene-pick", conMarca(dibujos.escenas(faint, false), pregunta), 144);
