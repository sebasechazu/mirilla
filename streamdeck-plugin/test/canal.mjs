// La otra punta de `the_plugin_talks_to_the_real_channel` (src/control.rs): el cliente del plugin
// contra el canal de verdad de Mirilla. Pide la segunda escena y espera a que quede activa.
import assert from "node:assert/strict";
import { MirillaClient } from "../com.sebasechazu.mirilla.sdPlugin/bin/mirilla-client.js";

const client = new MirillaClient();
let pedida = false;
setTimeout(() => {
  console.error("El canal no respondió en 15 segundos.");
  process.exit(1);
}, 15000);
client.on("state", (state) => {
  assert.deepEqual(state.scenes, ["Jugando", "Cámara"]);
  if (state.active_scene === 1) process.exit(0);
  if (!pedida) pedida = client.send({ cmd: "scene", index: 1 });
});
client.start();
