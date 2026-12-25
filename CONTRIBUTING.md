# Colaborar con Mirilla

Gracias por querer ayudar. El proyecto recién arranca y se mantiene en ratos libres, así que las
respuestas pueden tardar.

## Avisar de un error

Abrí un issue con el formulario *Informe de error*. Ayudan mucho la versión de Windows, la placa de
video y los pasos para que pase. Los problemas de seguridad no se cuentan en un issue: mirá
[SECURITY.md](SECURITY.md).

## Proponer una idea

Para algo más grande que un arreglo chico, abrí primero un issue y contá qué problema resuelve. Así
nadie trabaja en algo que después no se puede sumar. Lo que ya está planificado está
en [cambios.md](cambios.md).

Mirilla apunta a mantenerse simple y liviana, solo para Windows y en español e inglés. No se suman
plataformas externas fuera de Twitch y YouTube, fuentes de navegador, celular como fuente ni
perfiles complejos.

## Ramas y versiones

- `main` es la versión estable. Cada push publica una versión nueva en
  [Releases](https://github.com/sebasechazu/mirilla/releases), salvo que solo cambie documentación.
- Lo que está en prueba va en una rama aparte, con su pull request. La CI deja ahí el instalador y el portable para
  probarlos, en el artefacto `mirilla-windows-x64`. Se une a `main` cuando ya se probó.
- El número sale solo: si la versión de `Cargo.toml` ya se publicó, sube el último número (0.1.0, 0.1.1, 0.1.2…). Para pasar
  a la 0.2.0, cambiala en `Cargo.toml` y `Cargo.lock`.
- Las notas son la sección de esa versión en `CHANGELOG.md`. Si no hay, GitHub las arma con los cambios.

## Mandar un cambio

- Un solo tema por pull request. Contá qué cambia, por qué, cómo lo probaste y qué no pudiste probar.
- Compilá y probá como dice el [README](README.md#compilarla). Antes de subirlo, corré:

  ```sh
  cargo test --locked
  cargo clippy --locked --all-targets -- -D warnings
  ```

- Si se puede probar sin pantalla ni dispositivos, el cambio lleva su prueba. Si solo lo puede
  comprobar una persona (captura, codificación, interfaz), contá qué probaste a mano.
- Si toca la grabación o la transmisión, decí cuánto cuesta: CPU, memoria y tamaño del ejecutable,
  antes y después.
- Los textos de la interfaz pasan por `tr!("español", "english")` (definido en `src/i18n.rs`).
- Lo que se note al usar el programa lleva una línea en [CHANGELOG.md](CHANGELOG.md), en
  una sección *Sin publicar* arriba de todo.
- La maqueta interactiva (`docs/maqueta.html`) muestra cómo se ve y cómo se usa Mirilla, y `docs/index.html` es la landing del proyecto. Lo que explica o documenta va en
  [PRODUCT.md](PRODUCT.md) y [cambios.md](cambios.md).
- El código no usa rustfmt: no reformatees lo que no cambiás.
- Una dependencia nueva necesita un buen motivo, y su licencia tiene que estar aceptada en
  `deny.toml`.

Se acepta código escrito con ayuda de una IA, con las mismas condiciones: que lo hayas leído,
compilado y probado, y que lo digas en el pull request.

Al colaborar aceptás nuestro [Código de conducta](CODE_OF_CONDUCT.md) y que tu aporte quede bajo la
[licencia MIT](LICENSE).
