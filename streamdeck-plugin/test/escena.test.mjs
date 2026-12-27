import assert from "node:assert/strict";
import { test } from "node:test";
import { findScene, followScene } from "../com.sebasechazu.mirilla.sdPlugin/bin/escena.js";
import { wrapTitle } from "../com.sebasechazu.mirilla.sdPlugin/bin/textos.js";

test("la escena se busca por nombre, y nunca cae en otra", () => {
  const scenes = ["Jugando", "Charla", "Pausa"];
  assert.equal(findScene({}, scenes), null, "sin elegir");
  assert.equal(findScene({ index: 1, name: "Charla" }, scenes), 1);
  assert.equal(findScene({ index: 0, name: "Pausa" }, scenes), 2, "cambió de lugar");
  assert.equal(findScene({ name: "charla" }, scenes), 1, "guardada solo con el nombre");
  assert.equal(findScene({ index: 2 }, scenes), 2, "guardada solo con el lugar");
  assert.equal(findScene({ index: 7 }, scenes), null);
  assert.equal(findScene({ index: 1, name: "Cámara" }, scenes), null, "borrada");
  assert.equal(findScene({ index: 1, name: "A" }, ["A", "A"]), 1, "dos con el mismo nombre");
});

test("el botón sigue a su escena si se renombra o cambia de lugar", () => {
  const charla = { index: 1, name: "Charla" };
  assert.deepEqual(followScene(charla, ["Jugando", "Charla"], ["Jugando", "Entrevista"]), { index: 1, name: "Entrevista" });
  assert.deepEqual(followScene(charla, ["Jugando", "Charla"], ["Charla", "Jugando"]), { index: 0, name: "Charla" });
  assert.equal(followScene(charla, ["Jugando", "Charla"], ["Partida", "Charla"]), null, "se renombró otra");
  assert.equal(followScene(charla, ["Jugando", "Charla"], ["Jugando"]), null, "se borró");
  assert.equal(followScene(charla, null, ["Jugando", "Otra"]), null, "sin saber qué había antes, no adivina");
  assert.deepEqual(followScene({ index: 0 }, null, ["Jugando"]), { index: 0, name: "Jugando" }, "completa el nombre");
  assert.equal(followScene({}, null, ["Jugando"]), null);
});

test("los nombres largos entran en dos renglones", () => {
  assert.equal(wrapTitle("Charla"), "Charla");
  assert.equal(wrapTitle("Solo cámara"), "Solo\ncámara");
  assert.equal(wrapTitle("Ya vuelvo a jugar"), "Ya vuelvo\na jugar");
  assert.equal(wrapTitle("Entrevistando"), "Entrevist…");
  assert.equal(wrapTitle("Partida con amigos del barrio"), "Partida\ncon amigo…");
});
