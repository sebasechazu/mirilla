// Arma el .streamDeckPlugin con la herramienta oficial de Elgato y revisa lo que quedó adentro.
//
//   npm run package -- --out ../release/mirilla-streamdeck.streamDeckPlugin --version 0.1.4
//
// `streamdeck pack` valida antes de empaquetar: si al manifest le falta algo o una imagen no está,
// termina con error y no sale ningún archivo. Hace falta haber corrido `npm ci` y `npm run build`.
import { execFileSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const raiz = join(dirname(fileURLToPath(import.meta.url)), "..");
const plugin = "com.sebasechazu.mirilla.sdPlugin";
const { values } = parseArgs({ options: { out: { type: "string" }, version: { type: "string" } } });
if (!values.out || !values.version) throw new Error("Faltan --out y --version.");
const salida = resolve(values.out);

const temporal = mkdtempSync(join(tmpdir(), "mirilla-sd-"));
try {
  // El plugin compilado y solo las dependencias que usa al andar, según package-lock.json.
  const carpeta = join(temporal, plugin);
  cpSync(join(raiz, plugin), carpeta, { recursive: true });
  const { packages } = JSON.parse(readFileSync(join(raiz, "package-lock.json"), "utf8"));
  for (const [ruta, datos] of Object.entries(packages)) {
    if (ruta && !datos.dev) cpSync(join(raiz, ruta), join(carpeta, ruta), { recursive: true });
  }

  const cli = join(raiz, "node_modules/@elgato/cli/bin/streamdeck.mjs");
  const armado = join(temporal, "armado");
  execFileSync(process.execPath, [cli, "pack", carpeta, "--version", values.version, "--output", armado, "--no-update-check", "--no-file-list"], {
    stdio: "inherit",
  });
  const paquete = join(armado, "com.sebasechazu.mirilla.streamDeckPlugin");

  // Se abre como lo haría Stream Deck y se busca todo lo que nombra el manifest.
  const abierto = join(temporal, "abierto");
  mkdirSync(abierto);
  if (process.platform === "win32") execFileSync(join(process.env.SystemRoot, "System32/tar.exe"), ["-xf", paquete, "-C", abierto]);
  else execFileSync("unzip", ["-q", paquete, "-d", abierto]);
  const dentro = join(abierto, plugin);
  const manifest = JSON.parse(readFileSync(join(dentro, "manifest.json"), "utf8"));
  const imagenes = [manifest.Icon, manifest.CategoryIcon, ...manifest.Actions.flatMap((a) => [a.Icon, ...a.States.map((s) => s.Image)])];
  const sueltas = ["grabar", "transmitir", "microfono", "escena", "repeticion"].map((n) => `imgs/botones/${n}-sin.png`);
  const esperados = [
    manifest.CodePath,
    manifest.PropertyInspectorPath,
    "ui/ajustes.js",
    "ui/ajustes.css",
    "en.json",
    "package.json",
    "node_modules/@elgato/streamdeck/package.json",
    "imgs/botones/escena-elegir.png",
    ...sueltas,
    ...imagenes.flatMap((i) => [`${i}.png`, `${i}@2x.png`]),
  ];
  const faltan = esperados.filter((archivo) => !existsSync(join(dentro, archivo)));
  if (faltan.length > 0) throw new Error(`Al paquete le falta:\n  ${faltan.join("\n  ")}`);

  // Y se prueba que lo empaquetado arranque y ande.
  execFileSync(process.execPath, ["--test", join(raiz, "test/plugin.test.mjs")], {
    stdio: "inherit",
    env: { ...process.env, MIRILLA_PLUGIN: dentro },
  });

  mkdirSync(dirname(salida), { recursive: true });
  rmSync(salida, { force: true });
  cpSync(paquete, salida);
  console.log(`Listo: ${salida} (${manifest.Version}, ${esperados.length} archivos comprobados)`);
} finally {
  rmSync(temporal, { recursive: true, force: true });
}
