// Hace de Stream Deck (un WebSocket) y de Mirilla (el canal local), y comprueba el plugin entero.
// Con MIRILLA_PLUGIN prueba otra carpeta: así scripts/empaquetar.mjs prueba lo que empaquetó.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { rmSync } from "node:fs";
import net from "node:net";
import { dirname, join } from "node:path";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";
import { WebSocketServer } from "ws";

const PIPE = "\\\\.\\pipe\\mirilla-control";
const ID = "com.sebasechazu.mirilla";
const carpeta = process.env.MIRILLA_PLUGIN ?? join(dirname(fileURLToPath(import.meta.url)), `../${ID}.sdPlugin`);
// Fuera de Windows ese nombre es un archivo de la carpeta donde se corre, así que tiene que ser la misma.
process.chdir(carpeta);

const recibido = [];
let streamDeck;
let plugin;
let deck;
let mirilla;
let cliente;
let ordenes = [];
let estado = { recording: false, streaming: false, paused: false, mic_muted: false, replaying: false, active_scene: 0, scenes: ["Jugando", "Charla"] };

async function hasta(que, condicion) {
  const fin = Date.now() + 15000;
  for (;;) {
    const valor = condicion();
    if (valor) return valor;
    if (Date.now() > fin) throw new Error(`No llegó: ${que}\n${recibido.map((m) => JSON.stringify(m)).join("\n")}`);
    await new Promise((r) => setTimeout(r, 20));
  }
}
/** Lo último que el plugin mandó a un botón con ese evento. */
const ultimo = (context, event) => recibido.findLast((m) => m.context === context && m.event === event)?.payload;
const mandar = (event, accion, context, payload = {}) =>
  deck.send(JSON.stringify({ event, action: `${ID}.${accion}`, context, device: "d1", payload: { controller: "Keypad", isInMultiAction: false, coordinates: { column: 0, row: 0 }, settings: {}, ...payload } }));
const publicar = (cambio) => {
  estado = { ...estado, ...cambio };
  cliente?.write(`${JSON.stringify({ type: "state", ...estado })}\n`);
};

async function abrirMirilla() {
  if (process.platform !== "win32") rmSync(PIPE, { force: true });
  mirilla = net.createServer((sock) => {
    cliente = sock;
    let texto = "";
    sock.on("data", (d) => {
      texto += d;
      const lineas = texto.split("\n");
      texto = lineas.pop();
      for (const linea of lineas) {
        const orden = JSON.parse(linea);
        if (orden.cmd === "status") publicar({});
        else ordenes.push(orden);
      }
    });
    sock.on("error", () => {});
  });
  await new Promise((r) => mirilla.listen(PIPE, r));
}
async function cerrarMirilla() {
  cliente?.destroy();
  cliente = undefined;
  await new Promise((r) => mirilla.close(r));
}

before(async () => {
  streamDeck = new WebSocketServer({ host: "127.0.0.1", port: 0 });
  await new Promise((r) => streamDeck.on("listening", r));
  streamDeck.on("connection", (ws) => {
    deck = ws;
    ws.on("message", (m) => recibido.push(JSON.parse(m)));
  });
  const info = {
    application: { font: "Segoe UI", language: "es", platform: "windows", platformVersion: "10.0.0", version: "7.1.0.0" },
    plugin: { uuid: ID, version: "0.1.0.0" },
    devicePixelRatio: 1,
    colors: {},
    devices: [{ id: "d1", name: "Prueba", size: { columns: 5, rows: 3 }, type: 0 }],
  };
  const args = ["bin/plugin.js", "-port", String(streamDeck.address().port), "-pluginUUID", "u1", "-registerEvent", "registerPlugin", "-info", JSON.stringify(info)];
  plugin = spawn(process.execPath, args, { cwd: carpeta, stdio: "inherit" });
  await hasta("el registro", () => recibido.find((m) => m.event === "registerPlugin"));
});

after(async () => {
  const salio = new Promise((r) => plugin.on("exit", r));
  plugin.kill();
  await salio;
  if (mirilla?.listening) await cerrarMirilla();
  for (const ws of streamDeck.clients) ws.terminate();
  streamDeck.close();
  rmSync("logs", { recursive: true, force: true });
});

test("sin conexión, cada botón dice qué falta y al tocarlo avisa", async () => {
  mandar("willAppear", "record", "grabar");
  mandar("willAppear", "scene", "escena");
  await hasta("el aviso", () => ultimo("grabar", "setTitle")?.title === "Sin\nconexión");
  assert.equal(ultimo("grabar", "setImage").image, "imgs/record-off.png");

  deck.send(JSON.stringify({ event: "applicationDidTerminate", payload: { application: "mirilla.exe" } }));
  await hasta("que está cerrada", () => ultimo("grabar", "setTitle")?.title === "Abrí\nMirilla");
  deck.send(JSON.stringify({ event: "applicationDidLaunch", payload: { application: "mirilla.exe" } }));
  await hasta("que falta el permiso", () => ultimo("grabar", "setTitle")?.title === "Permití\ncontrol");

  mandar("keyDown", "record", "grabar");
  await hasta("la alerta", () => recibido.find((m) => m.event === "showAlert" && m.context === "grabar"));

  mandar("propertyInspectorDidAppear", "scene", "escena");
  mandar("sendToPlugin", "scene", "escena", "status");
  const aviso = await hasta("el aviso en los ajustes", () => ultimo("escena", "sendToPropertyInspector"));
  assert.deepEqual(aviso, { link: "blocked", scenes: null, replaying: null });
});

test("al permitir el control se conecta solo y sigue el estado", async () => {
  await abrirMirilla();
  await hasta("el botón normal", () => ultimo("grabar", "setTitle") && ultimo("grabar", "setTitle").title === undefined);
  assert.equal(ultimo("grabar", "setImage").image, undefined);

  mandar("keyDown", "record", "grabar");
  await hasta("la orden", () => ordenes.some((o) => o.cmd === "record"));
  publicar({ recording: true });
  await hasta("grabando", () => ultimo("grabar", "setState")?.state === 1);

  mandar("willAppear", "savereplay", "repeticion");
  mandar("keyDown", "savereplay", "repeticion");
  await hasta("la alerta sin repetición", () => recibido.find((m) => m.event === "showAlert" && m.context === "repeticion"));
  publicar({ replaying: true });
  await hasta("que llegue", () => ultimo("escena", "sendToPropertyInspector").replaying === true);
  mandar("keyDown", "savereplay", "repeticion");
  await hasta("guardar", () => ordenes.some((o) => o.cmd === "save_replay"));
});

test("el botón Escena usa la elegida, la sigue si se renombra y avisa si se borra", async () => {
  assert.equal(ultimo("escena", "setTitle").title, "Elegí\nescena");
  ordenes = [];
  mandar("keyDown", "scene", "escena");
  await hasta("la alerta sin elegir", () => recibido.find((m) => m.event === "showAlert" && m.context === "escena"));
  assert.deepEqual(ordenes, []);

  let settings = { index: 1, name: "Charla" };
  mandar("didReceiveSettings", "scene", "escena", { settings });
  await hasta("el nombre", () => ultimo("escena", "setTitle").title === "Charla");
  mandar("keyDown", "scene", "escena", { settings });
  assert.deepEqual(await hasta("la orden", () => ordenes[0]), { cmd: "scene", index: 1 });
  publicar({ active_scene: 1 });
  await hasta("la escena activa", () => ultimo("escena", "setState").state === 1);

  publicar({ scenes: ["Jugando", "Entrevista"] });
  settings = await hasta("el nombre nuevo", () => ultimo("escena", "setSettings"));
  assert.deepEqual(settings, { index: 1, name: "Entrevista" });
  await hasta("el título nuevo", () => ultimo("escena", "setTitle").title === "Entrevista");

  publicar({ scenes: ["Jugando"], active_scene: 0 });
  await hasta("el aviso", () => ultimo("escena", "setImage").image === "imgs/scene-pick.png");
  ordenes = [];
  const alertas = () => recibido.filter((m) => m.event === "showAlert" && m.context === "escena").length;
  const antes = alertas();
  mandar("keyDown", "scene", "escena", { settings });
  await hasta("la alerta de borrada", () => alertas() > antes);
  assert.deepEqual(ordenes, []);
});

test("pausa, captura, ventanita y chat mandan su orden solo cuando se puede", async () => {
  const alerta = (context) => recibido.some((m) => m.event === "showAlert" && m.context === context);
  for (const accion of ["pause", "screenshot", "overlay", "chat"]) mandar("willAppear", accion, accion);
  ordenes = [];
  mandar("keyDown", "chat", "chat");
  await hasta("la alerta sin transmitir", () => alerta("chat"));
  for (const accion of ["pause", "screenshot", "overlay"]) mandar("keyDown", accion, accion);
  await hasta("las tres órdenes", () => ordenes.length === 3);
  assert.deepEqual(ordenes.map((o) => o.cmd), ["pause", "screenshot", "overlay"]);

  publicar({ paused: true, streaming: true });
  await hasta("en pausa", () => ultimo("pause", "setState").state === 1);
  mandar("keyDown", "chat", "chat");
  await hasta("el chat", () => ordenes.at(-1).cmd === "chat");
});

test("si Mirilla se cierra, avisa, y al volver se conecta de nuevo", async () => {
  await cerrarMirilla();
  await hasta("el aviso", () => ultimo("grabar", "setImage").image === "imgs/record-off.png");
  await abrirMirilla();
  await hasta("grabando otra vez", () => ultimo("grabar", "setImage").image === undefined && ultimo("grabar", "setState").state === 1);
});
