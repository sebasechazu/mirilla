import streamDeck, {
  SingletonAction,
  type DidReceiveSettingsEvent,
  type KeyAction,
  type KeyDownEvent,
  type SendToPluginEvent,
  type WillAppearEvent,
  type WillDisappearEvent,
} from "@elgato/streamdeck";
import { findScene, followScene, type SceneSettings } from "./escena.js";
import { MirillaClient, type MirillaCommand, type MirillaState } from "./mirilla-client.js";
import { linkTitle, pickSceneTitle, wrapTitle, type Link } from "./textos.js";

const client = new MirillaClient();
const language = streamDeck.info.application.language;

/** Cómo se ve un botón. Sin `image` o sin `title`, van los del manifest. */
type Look = { state: 0 | 1; image?: string; title?: string };

/** Un botón de Mirilla: se dibuja según el estado, y al tocarlo manda una orden o avisa que no puede. */
abstract class MirillaAction extends SingletonAction<SceneSettings> {
  override readonly manifestId: string;

  /** `name` es el final de su UUID en el manifest y el nombre de sus imágenes. */
  constructor(private readonly name: string) {
    super();
    this.manifestId = `com.sebasechazu.mirilla.${name}`;
  }

  /** Lo último que se dibujó en cada botón, para no repetirlo. */
  private readonly drawn = new Map<string, string>();
  protected readonly settings = new Map<string, SceneSettings>();

  protected look(_state: MirillaState, _settings: SceneSettings): Look {
    return { state: 0 };
  }
  /** La orden para Mirilla, o `null` si ahora no se puede. */
  protected abstract command(state: MirillaState, settings: SceneSettings): MirillaCommand | null;

  override async onWillAppear(ev: WillAppearEvent<SceneSettings>): Promise<void> {
    this.settings.set(ev.action.id, ev.payload.settings);
    this.drawn.delete(ev.action.id);
    if (ev.action.isKey()) await this.draw(ev.action);
  }

  override onWillDisappear(ev: WillDisappearEvent<SceneSettings>): void {
    this.settings.delete(ev.action.id);
    this.drawn.delete(ev.action.id);
  }

  override async onDidReceiveSettings(ev: DidReceiveSettingsEvent<SceneSettings>): Promise<void> {
    this.settings.set(ev.action.id, ev.payload.settings);
    if (ev.action.isKey()) await this.draw(ev.action);
  }

  override async onKeyDown(ev: KeyDownEvent<SceneSettings>): Promise<void> {
    const command = client.state && this.command(client.state, ev.payload.settings);
    if (!command || !client.send(command)) await ev.action.showAlert();
  }

  /** La pantalla de ajustes se abrió y pide cómo está todo. */
  override async onSendToPlugin(_ev: SendToPluginEvent<string, SceneSettings>): Promise<void> {
    await tellInspector();
  }

  async drawAll(): Promise<void> {
    await Promise.all([...this.actions].map((a) => (a.isKey() ? this.draw(a) : undefined)));
  }

  protected async draw(key: KeyAction<SceneSettings>): Promise<void> {
    const { link, state } = client;
    let look: Look = { state: 0 };
    if (state) look = this.look(state, this.settings.get(key.id) ?? {});
    else if (link !== "connecting") look = { state: 0, image: `imgs/${this.name}-off.png`, title: linkTitle(link, language) };

    const next = JSON.stringify(look);
    if (this.drawn.get(key.id) === next) return;
    this.drawn.set(key.id, next);
    await Promise.all([key.setState(look.state), key.setImage(look.image), key.setTitle(look.title)]);
  }
}

/** Un botón con una orden fija. `isOn` dice cuándo va el segundo estado, y `canPress`, cuándo se puede tocar. */
class ToggleAction extends MirillaAction {
  constructor(
    name: string,
    private readonly cmd: Exclude<MirillaCommand["cmd"], "scene">,
    private readonly on: { isOn?: (s: MirillaState) => boolean; canPress?: (s: MirillaState) => boolean } = {},
  ) {
    super(name);
  }

  protected override look(s: MirillaState): Look {
    return { state: this.on.isOn?.(s) ? 1 : 0 };
  }

  protected command(s: MirillaState): MirillaCommand | null {
    return this.on.canPress?.(s) === false ? null : { cmd: this.cmd };
  }
}

class SceneAction extends MirillaAction {
  constructor() {
    super("scene");
  }

  protected override look(s: MirillaState, settings: SceneSettings): Look {
    const at = findScene(settings, s.scenes);
    if (at === null) {
      return { state: 0, image: "imgs/scene-pick.png", title: settings.name ? wrapTitle(settings.name) : pickSceneTitle(language) };
    }
    return { state: s.active_scene === at ? 1 : 0, title: wrapTitle(s.scenes[at]) };
  }

  protected command(s: MirillaState, settings: SceneSettings): MirillaCommand | null {
    const index = findScene(settings, s.scenes);
    return index === null ? null : { cmd: "scene", index };
  }

  /** Si la escena de un botón se renombró o cambió de lugar, el botón la sigue. */
  async follow(before: string[] | null, now: string[]): Promise<void> {
    for (const key of this.actions) {
      const next = followScene(this.settings.get(key.id) ?? {}, before, now);
      if (!next) continue;
      this.settings.set(key.id, next);
      await key.setSettings(next);
    }
  }
}

const scene = new SceneAction();
// Lo que Mirilla pasaría por alto (pausar sin grabar, abrir el chat sin transmitir) avisa en el botón.
const actions: MirillaAction[] = [
  new ToggleAction("record", "record", { isOn: (s) => s.recording }),
  new ToggleAction("pause", "pause", { isOn: (s) => s.paused, canPress: (s) => s.recording }),
  new ToggleAction("stream", "stream", { isOn: (s) => s.streaming }),
  new ToggleAction("mic", "mic", { isOn: (s) => s.mic_muted }),
  scene,
  new ToggleAction("savereplay", "save_replay", { canPress: (s) => s.replaying }),
  new ToggleAction("screenshot", "screenshot"),
  new ToggleAction("overlay", "overlay", { canPress: (s) => s.recording || s.streaming || s.replaying }),
  new ToggleAction("chat", "chat", { canPress: (s) => s.streaming }),
];

async function tellInspector(): Promise<void> {
  await streamDeck.ui.sendToPropertyInspector({
    link: client.link,
    scenes: client.state?.scenes ?? null,
    replaying: client.state?.replaying ?? null,
  });
}

async function refresh(): Promise<void> {
  await Promise.all([...actions.map((a) => a.drawAll()), tellInspector()]);
}

for (const action of actions) streamDeck.actions.registerAction(action);
streamDeck.system.onApplicationDidLaunch(() => client.setAppOpen(true));
streamDeck.system.onApplicationDidTerminate(() => client.setAppOpen(false));

let lastScenes: string[] | null = null;
client.on("link", (link: Link) => {
  // Sin conexión no se ve qué pasó con la lista: al volver, no se adivina ningún cambio de nombre.
  if (link !== "ok") lastScenes = null;
  void refresh();
});
client.on("state", (state: MirillaState) => {
  const before = lastScenes;
  lastScenes = state.scenes;
  void scene.follow(before, state.scenes).then(refresh);
});

client.start();
streamDeck.connect();
