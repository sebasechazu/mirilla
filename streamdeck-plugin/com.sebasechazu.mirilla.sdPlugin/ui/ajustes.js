// La pantalla de ajustes de los botones: dice cómo está la conexión con Mirilla y, en el botón
// Escena, deja elegir cuál. Habla con el plugin por Stream Deck; no se conecta a nada más.
"use strict";

const TEXTOS = {
  es: {
    escena: "Escena",
    connecting: "Buscando Mirilla…",
    ok: "Conectado con Mirilla.",
    closed: "Mirilla está cerrada. Abrila y el botón se conecta solo.",
    blocked:
      "Mirilla está abierta, pero no permite el control. En Mirilla, entrá en Ajustes › General y activá «Permitir control local (Stream Deck)».",
    unknown:
      "No hay conexión con Mirilla. Fijate que esté abierta y que en Ajustes › General esté activado «Permitir control local (Stream Deck)».",
    elegi: "Elegí una escena…",
    falta: (n) => `${n} (ya no está)`,
    notaFalta: (n) => `La escena «${n}» ya no está en Mirilla. Elegí otra para que el botón vuelva a andar.`,
    notaSin: "Cuando Mirilla esté conectada vas a poder elegir la escena.",
    repeticion: "La repetición está apagada en Mirilla. Prendela para poder guardarla con este botón.",
    pause: "Anda mientras grabás.",
    overlay: "Anda mientras grabás o transmitís.",
    chat: "Anda mientras transmitís.",
  },
  en: {
    escena: "Scene",
    connecting: "Looking for Mirilla…",
    ok: "Connected to Mirilla.",
    closed: "Mirilla is closed. Open it and the button connects by itself.",
    blocked:
      "Mirilla is open but doesn't allow control. In Mirilla, go to Settings › General and turn on “Allow local control (Stream Deck)”.",
    unknown:
      "Not connected to Mirilla. Check that it is open and that “Allow local control (Stream Deck)” is on in Settings › General.",
    elegi: "Pick a scene…",
    falta: (n) => `${n} (no longer there)`,
    notaFalta: (n) => `The scene “${n}” is no longer in Mirilla. Pick another one so the button works again.`,
    notaSin: "You can pick the scene once Mirilla is connected.",
    repeticion: "Replay is off in Mirilla. Turn it on to save it with this button.",
    pause: "Works while you record.",
    overlay: "Works while you record or stream.",
    chat: "Works while you stream.",
  },
};

const ESCENA = "com.sebasechazu.mirilla.scene";
const REPETICION = "com.sebasechazu.mirilla.savereplay";
const $ = (id) => document.getElementById(id);

let t = TEXTOS.es;
let socket;
let uuid;
let action;
let settings = {};
let estado = { link: "connecting", scenes: null, replaying: null };

const enviar = (event, payload) => socket.send(JSON.stringify({ event, action, context: uuid, payload }));

/** La misma regla que usa el plugin (src/escena.ts): por nombre, y por lugar si no hay nombre. */
function buscar(scenes) {
  const { index, name } = settings;
  if (!name) return index >= 0 && index < scenes.length ? index : -1;
  if (scenes[index] === name) return index;
  const igual = scenes.indexOf(name);
  return igual !== -1 ? igual : scenes.findIndex((s) => s.toLowerCase() === name.toLowerCase());
}

function opcion(texto, valor, apagada) {
  const o = document.createElement("option");
  o.textContent = texto;
  o.value = valor;
  o.disabled = apagada;
  return o;
}

function dibujar() {
  const { link, scenes, replaying } = estado;
  const conexion = $("conexion");
  conexion.textContent = t[link];
  conexion.className = link === "ok" ? "bien" : link === "connecting" ? "" : "mal";

  let nota = "";
  if (action === ESCENA) {
    const lista = $("escena");
    const elegida = scenes ? buscar(scenes) : -1;
    const opciones = (scenes ?? []).map((s, i) => opcion(s, String(i), false));
    if (elegida === -1) {
      const texto = !settings.name ? t.elegi : scenes ? t.falta(settings.name) : settings.name;
      opciones.unshift(opcion(texto, "", true));
    }
    lista.replaceChildren(...opciones);
    lista.value = elegida === -1 ? "" : String(elegida);
    lista.disabled = !scenes;
    $("fila-escena").hidden = false;
    if (!scenes) nota = link === "connecting" ? "" : t.notaSin;
    else if (elegida === -1 && settings.name) nota = t.notaFalta(settings.name);
  } else if (action === REPETICION && replaying === false) {
    nota = t.repeticion;
  } else {
    nota = t[action.split(".").at(-1)] ?? "";
  }
  $("nota").textContent = nota;
  $("nota").hidden = nota === "";
}

$("escena").addEventListener("change", (ev) => {
  const index = Number(ev.target.value);
  if (ev.target.value === "" || !estado.scenes?.[index]) return;
  settings = { index, name: estado.scenes[index] };
  enviar("setSettings", settings);
  dibujar();
});

// Stream Deck llama a esta función cuando abre la pantalla.
window.connectElgatoStreamDeckSocket = (port, inUuid, registerEvent, inInfo, inActionInfo) => {
  const info = JSON.parse(inInfo);
  const actionInfo = JSON.parse(inActionInfo);
  t = info.application.language === "en" ? TEXTOS.en : TEXTOS.es;
  document.documentElement.lang = t === TEXTOS.en ? "en" : "es";
  uuid = inUuid;
  action = actionInfo.action;
  settings = actionInfo.payload.settings ?? {};
  document.querySelector("label[for=escena]").textContent = t.escena;
  dibujar();

  socket = new WebSocket(`ws://127.0.0.1:${port}`);
  socket.onopen = () => {
    socket.send(JSON.stringify({ event: registerEvent, uuid }));
    enviar("sendToPlugin", "status");
  };
  socket.onmessage = (ev) => {
    const msg = JSON.parse(ev.data);
    if (msg.event === "sendToPropertyInspector") estado = msg.payload;
    else if (msg.event === "didReceiveSettings") settings = msg.payload.settings;
    else return;
    dibujar();
  };
};
