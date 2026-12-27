/** Lo que guarda cada botón Escena. `index` ayuda cuando dos escenas se llaman igual. */
export type SceneSettings = { index?: number; name?: string };

/**
 * En qué lugar de la lista está la escena del botón, o `null` si no eligió ninguna o ya no existe.
 * Nunca cae en otra escena: un botón que cambia a una que nadie eligió es peor que uno que avisa.
 */
export function findScene(settings: SceneSettings, scenes: string[]): number | null {
  const { index, name } = settings;
  if (name === undefined || name === "") {
    return index !== undefined && index >= 0 && index < scenes.length ? index : null;
  }
  if (index !== undefined && scenes[index] === name) return index;
  const exact = scenes.indexOf(name);
  if (exact !== -1) return exact;
  const lower = name.toLowerCase();
  const loose = scenes.findIndex((s) => s.toLowerCase() === lower);
  return loose === -1 ? null : loose;
}

/**
 * Los ajustes que tiene que guardar un botón después de que cambió la lista, o `null` si quedan igual.
 * Mirilla manda solo los nombres: si la lista mide lo mismo y cambió uno solo, esa escena se renombró.
 */
export function followScene(settings: SceneSettings, before: string[] | null, now: string[]): SceneSettings | null {
  let at = findScene(settings, now);
  if (at === null && before !== null && before.length === now.length) {
    const changed = now.flatMap((name, i) => (name === before[i] ? [] : [i]));
    if (changed.length === 1 && findScene(settings, before) === changed[0]) at = changed[0];
  }
  if (at === null || (settings.index === at && settings.name === now[at])) return null;
  return { index: at, name: now[at] };
}
