# Plugin de Stream Deck para Mirilla

Plugin oficial en TypeScript usando `@elgato/streamdeck` que controla Mirilla por el canal local `\\.\pipe\mirilla-control` (sin abrir puertos de red).

## Acciones incluidas (v0.1)

- **Grabar** (`com.sebasechazu.mirilla.record`): inicia o detiene la grabación y refleja el estado.
- **Transmitir** (`com.sebasechazu.mirilla.stream`): inicia o detiene la transmisión y refleja el estado.
- **Micrófono** (`com.sebasechazu.mirilla.mic`): silencia o activa el micrófono y refleja el estado.
- **Escena** (`com.sebasechazu.mirilla.scene`): cambia a la escena configurada (por índice o nombre) y muestra cuál está activa.
- **Guardar repetición** (`com.sebasechazu.mirilla.savereplay`): guarda el clip de repetición instantánea.

## Cómo activarlo

1. En Mirilla, abrí **Ajustes › General** y activá **Permitir control local (Stream Deck)**.
2. Compilá el plugin:

```bash
cd streamdeck-plugin
npm install
npm run build
```

3. Enlazá `com.sebasechazu.mirilla.sdPlugin` en la carpeta de plugins de Elgato Stream Deck (`%APPDATA%\Elgato\StreamDeck\Plugins`).
