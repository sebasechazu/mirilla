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

Hay partes que se van a sacar: TikTok LIVE, Kick, Facebook Live, el servidor personalizado, el celular como
fuente, el buscador de tipografías, la mejora de resolución y los idiomas que no
son español ni inglés. No conviene mandar mejoras para ellas.

## Mandar un cambio

- Un solo tema por pull request. Contá qué cambia, por qué, cómo lo probaste y qué no pudiste probar.
- Compilá y probá como dice el [README](README.md#compilarlo). Antes de subirlo, corré:

  ```sh
  cargo test --locked
  cargo clippy --locked --all-targets -- -D warnings
  ```

- Si se puede probar sin pantalla ni dispositivos, el cambio lleva su prueba. Si solo lo puede
  comprobar una persona (captura, codificación, interfaz), contá qué probaste a mano.
- Si toca la grabación o la transmisión, decí cuánto cuesta: CPU, memoria y tamaño del ejecutable,
  antes y después.
- Los textos de la interfaz pasan por `tr!`, en español e inglés, y llevan traducción en cada tabla
  de `src/i18n/`. Una prueba revisa que no falte ninguna.
- Lo que se note al usar el programa lleva una línea en [CHANGELOG.md](CHANGELOG.md), en
  *Sin publicar*.
- La maqueta interactiva (`docs/maqueta.html`) muestra cómo se ve y cómo se usa Mirilla, y `docs/index.html` es la landing del proyecto. Lo que explica o documenta va en
  [PRODUCT.md](PRODUCT.md) y [cambios.md](cambios.md).
- El código no usa rustfmt: no reformatees lo que no cambiás.
- Una dependencia nueva necesita un buen motivo, y su licencia tiene que estar aceptada en
  `deny.toml`.

Se acepta código escrito con ayuda de una IA, con las mismas condiciones: que lo hayas leído,
compilado y probado, y que lo digas en el pull request.

Al colaborar aceptás que tu aporte quede bajo la [licencia MIT](LICENSE).
