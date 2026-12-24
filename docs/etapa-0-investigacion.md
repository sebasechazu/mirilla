# Etapa 0: investigación

Resultado de buscar en la web (24/12/2026). Son hallazgos de documentación y de respuestas de la comunidad. **Nada está
probado en una máquina con Windows**, y lo marcado como «a probar» hay que medirlo antes de darlo por cierto.

## 1. Detectar pantalla completa exclusiva sin Direct3D

- `SHQueryUserNotificationState` distingue `QUNS_RUNNING_D3D_FULL_SCREEN`, pero solo ve aplicaciones Direct3D. Otros
  casos (OpenGL, Vulkan) no se detectan por ahí.
- Alternativa general: comparar el rectángulo de la ventana en primer plano (`GetForegroundWindow` + `GetWindowRect`) con el
  del monitor (`MonitorFromWindow` + `GetMonitorInfo`). Si lo cubre entero, está a pantalla completa. No distingue
  «exclusiva» de «ventana sin bordes», pero eso no hace falta: **ambas se avisan distinto**. Hay que excluir el escritorio
  (`Progman`, `WorkerW`) y la propia Mirilla.
- Para distinguir exclusiva de sin bordes: el estilo de la ventana (`WS_POPUP` sin `WS_CAPTION`) y el cambio de modo de
  pantalla orientan, pero **a probar** con juegos reales.
- **Propuesta:** combinar las dos: `SHQueryUserNotificationState` primero y el chequeo de rectángulo como respaldo.

## 2. Contra qué servidor medir la subida

- Twitch publica la lista de servidores de ingesta en `https://ingest.twitch.tv/ingests`, sin autenticación.
- Hay una prueba oficial: agregar `?bandwidthtest=true` a la clave de transmisión. Transmite a un servidor de Twitch sin
  salir en vivo; se ve en inspector.twitch.tv. Sirve de referencia, pero necesita la clave del usuario.
- Herramientas de terceros (TwitchTest) miden ancho de banda, calidad y RTT contra esos servidores.
- **Propuesta:** medir contra el servidor de ingesta elegido para transmitir (el que ya usa Mirilla), no contra uno propio.
  Para el aviso de «la subida no alcanza», alcanza con medir lo que el RTMP logra enviar durante la transmisión.
  **A decidir:** si se mide antes de transmitir (hace falta un servidor) o solo en vivo.

## 3. Leer el uso de la placa

- Contadores PDH `\GPU Engine(*)\Utilization Percentage`: sirven para NVIDIA, AMD e Intel, sin librerías externas, y coinciden
  con el Administrador de tareas. Hay que sumar los motores del mismo tipo (`engtype_3D`, `engtype_VideoEncode`).
- Miden tiempo ocupado del planificador, no carga real de cálculo.
- NVML solo sirve para NVIDIA; DXGI no da porcentaje de uso (solo memoria).
- **Propuesta:** PDH, mirando `3D` (juego) y `VideoEncode` (codificador). **A probar** en las tres marcas.

## 4. Cambiar la calidad en caliente (NVENC, AMF, Quick Sync)

- En Media Foundation se cambia con `ICodecAPI::SetValue(CODECAPI_AVEncCommonMeanBitRate)`. Microsoft lo soporta, pero con
  encoders por hardware **depende del driver**: puede aplicarse tarde, ignorarse o devolver error.
- Solo vale en control de tasa CBR o VBR con tope; en modo calidad se ignora.
- Si el driver lo rechaza o lo ignora, el respaldo es reconstruir el codificador y seguir desde un cuadro clave.
- **Propuesta:** intentar el cambio en caliente, verificar que la tasa de salida cambió y, si no, reconstruir. Eso ya
  está previsto en la etapa 6. **A probar** en NVENC, AMF y Quick Sync reales.

## 5. Chat de YouTube (cupo y verificación)

- `liveChatMessages.list` cuesta **5 unidades** por consulta (según la tabla de cuotas de Google) y el cupo por defecto es
  de **10.000 unidades por día**: unas 2.000 consultas, unos 33 minutos si se consulta cada segundo.
- Hay que respetar `pollingIntervalMillis` de la respuesta. Aun así, un cupo compartido entre todos los usuarios de una
  app pública se agotaría rápido; subirlo exige pasar la auditoría de Google.
- **Sigue fuera** (como dice el plan) hasta decidir si se pide la ampliación de cupo y la verificación, o si cada usuario
  usa su propio proyecto de Google (cupo propio, pero configuración pesada).
