# Plugin de Stream Deck para Mirilla

Plugin en TypeScript con `@elgato/streamdeck` que controla Mirilla por el canal local `\\.\pipe\mirilla-control` (sin
abrir puertos de red). Necesita Windows 10 y Stream Deck 6.6, o más nuevos.

## Botones

| Botón | Qué hace | Cómo se ve |
| --- | --- | --- |
| **Grabar** | Empieza o termina la grabación | Rojo y «REC» mientras graba |
| **Pausar** | Pausa la grabación o la sigue | Amarillo y «En pausa» |
| **Transmitir** | Empieza o termina la transmisión | Rojo y «EN VIVO» al aire |
| **Micrófono** | Lo silencia o lo activa | Amarillo, tachado y «Mudo» |
| **Escena** | Cambia a la escena que elegís en sus ajustes | Amarillo cuando es la activa |
| **Guardar repetición** | Guarda la repetición instantánea, si está prendida en Mirilla | Siempre igual |
| **Captura** | Guarda una captura | Siempre igual |
| **Ventanita** | Agranda Mirilla o vuelve a la ventanita, mientras grabás o transmitís | Siempre igual |
| **Chat** | Abre o cierra el chat en la ventanita, mientras transmitís | Siempre igual |

Si en ese momento no se puede (pausar sin grabar, por ejemplo), al tocarlo aparece el aviso de Stream Deck.

## Cómo se usa

1. En Mirilla, abrí **Ajustes › General** y activá **Permitir control local (Stream Deck)**. Viene apagado.
2. Bajá el `.streamDeckPlugin` de la [última versión](https://github.com/sebasechazu/mirilla/releases/latest) y abrilo con
   doble clic.
3. Arrastrá los botones. En cada **Escena**, elegí cuál en sus ajustes, abajo en la ventana de Stream Deck.

## Si un botón no anda

Con un signo de admiración no hay conexión, y al tocarlo no hace nada. El plugin reintenta cada 2 segundos.

- **Abrí Mirilla:** está cerrada.
- **Permití control:** está abierta, pero falta el paso 1.
- **Sin conexión:** puede ser cualquiera de las dos. Stream Deck todavía no le dijo al plugin si Mirilla está abierta.

Un signo de pregunta en el botón Escena quiere decir que falta elegirla, o que la elegida ya no está en Mirilla.

El botón guarda el nombre de la escena y su lugar. Si la renombrás o la movés con el plugin conectado, la sigue. Si la
renombrás sin conexión, hay que elegirla de nuevo: nunca cambia a otra por las dudas.

## Compilar

Con Node 20 o más nuevo:

```bash
cd streamdeck-plugin
npm ci
npm run build
npm test
npm run package -- --out ../release/mirilla.streamDeckPlugin --version 0.1.0
```

- `npm test` hace de Stream Deck y de Mirilla, y comprueba el plugin entero sin tener ninguno de los dos.
- `npm run package` lo arma con la [herramienta oficial de Elgato](https://docs.elgato.com/streamdeck/cli/intro/), que lo
  valida antes. Si al `manifest.json` le falta algo o una imagen no está, no sale ningún archivo. Después abre lo que
  armó, busca todo lo que nombra el manifest y lo prueba. La CI y la publicación usan este mismo comando.

Los dibujos están en `scripts/iconos.mjs`, que explica cómo volver a generarlos.
