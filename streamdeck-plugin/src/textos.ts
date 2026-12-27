/**
 * Cómo está la conexión con Mirilla:
 * - `connecting`: el plugin recién arrancó y todavía no probó.
 * - `ok`: conectado.
 * - `closed`: Mirilla no está abierta.
 * - `blocked`: Mirilla está abierta y no abre el canal: falta activar «Permitir control local».
 * - `unknown`: no hay conexión y Stream Deck no dijo si Mirilla está abierta.
 */
export type Link = "connecting" | "ok" | "closed" | "blocked" | "unknown";

/** Lo que dice el botón cuando no puede hacer nada. Entra en dos renglones cortos. */
export function linkTitle(link: Link, language: string): string | undefined {
  const en = language === "en";
  switch (link) {
    case "closed":
      return en ? "Open\nMirilla" : "Abrí\nMirilla";
    case "blocked":
      return en ? "Allow\ncontrol" : "Permití\ncontrol";
    case "unknown":
      return en ? "Not\nconnected" : "Sin\nconexión";
    default:
      return undefined;
  }
}

export function pickSceneTitle(language: string): string {
  return language === "en" ? "Pick a\nscene" : "Elegí\nescena";
}

const LINE = 10;

/** Parte un nombre en dos renglones como mucho: Stream Deck no lo hace, y lo que sobra no se ve. */
export function wrapTitle(name: string): string {
  const cut = (s: string) => (s.length > LINE ? `${s.slice(0, LINE - 1).trimEnd()}…` : s);
  const words = name.trim().split(/\s+/);
  let first = words.shift() ?? "";
  while (words.length > 0 && first.length + 1 + words[0].length <= LINE) first += ` ${words.shift()}`;
  return words.length > 0 ? `${cut(first)}\n${cut(words.join(" "))}` : cut(first);
}
