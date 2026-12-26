import streamDeck, { SingletonAction, type KeyDownEvent, type WillAppearEvent } from "@elgato/streamdeck";
import { MirillaClient, type MirillaState } from "./mirilla-client.js";

const client = new MirillaClient();

function refreshAll(actions: SingletonAction[], render: (action: SingletonAction, state: MirillaState | null) => Promise<void>): void {
  const run = () => {
    for (const a of actions) void render(a, client.state);
  };
  client.on("state", run);
  client.on("disconnected", run);
}

class RecordAction extends SingletonAction {
  override readonly manifestId = "com.sebasechazu.mirilla.record";
  override async onWillAppear(ev: WillAppearEvent): Promise<void> {
    if (ev.action.isKey()) await ev.action.setState(client.state?.recording ? 1 : 0);
  }
  override async onKeyDown(): Promise<void> {
    client.send({ cmd: "record" });
  }
}

class StreamAction extends SingletonAction {
  override readonly manifestId = "com.sebasechazu.mirilla.stream";
  override async onWillAppear(ev: WillAppearEvent): Promise<void> {
    if (ev.action.isKey()) await ev.action.setState(client.state?.streaming ? 1 : 0);
  }
  override async onKeyDown(): Promise<void> {
    client.send({ cmd: "stream" });
  }
}

class MicAction extends SingletonAction {
  override readonly manifestId = "com.sebasechazu.mirilla.mic";
  override async onWillAppear(ev: WillAppearEvent): Promise<void> {
    if (ev.action.isKey()) await ev.action.setState(client.state?.mic_muted ? 1 : 0);
  }
  override async onKeyDown(): Promise<void> {
    client.send({ cmd: "mic" });
  }
}

type SceneSettings = { index?: number; name?: string };

class SceneAction extends SingletonAction<SceneSettings> {
  override readonly manifestId = "com.sebasechazu.mirilla.scene";
  override async onWillAppear(ev: WillAppearEvent<SceneSettings>): Promise<void> {
    const idx = ev.payload.settings.index ?? 0;
    const label = ev.payload.settings.name || client.state?.scenes[idx] || `Escena ${idx + 1}`;
    await ev.action.setTitle(label);
    if (ev.action.isKey()) await ev.action.setState(client.state?.active_scene === idx ? 1 : 0);
  }
  override async onKeyDown(ev: KeyDownEvent<SceneSettings>): Promise<void> {
    if (ev.payload.settings.name) {
      client.send({ cmd: "scene", name: ev.payload.settings.name });
    } else {
      client.send({ cmd: "scene", index: ev.payload.settings.index ?? 0 });
    }
  }
}

class SaveReplayAction extends SingletonAction {
  override readonly manifestId = "com.sebasechazu.mirilla.savereplay";
  override async onKeyDown(): Promise<void> {
    client.send({ cmd: "save_replay" });
  }
}

const record = new RecordAction();
const stream = new StreamAction();
const mic = new MicAction();
const scene = new SceneAction();
const saveReplay = new SaveReplayAction();

streamDeck.actions.registerAction(record);
streamDeck.actions.registerAction(stream);
streamDeck.actions.registerAction(mic);
streamDeck.actions.registerAction(scene);
streamDeck.actions.registerAction(saveReplay);

refreshAll([record], async (a, s) => {
  for (const act of a.actions) if (act.isKey()) await act.setState(s?.recording ? 1 : 0);
});
refreshAll([stream], async (a, s) => {
  for (const act of a.actions) if (act.isKey()) await act.setState(s?.streaming ? 1 : 0);
});
refreshAll([mic], async (a, s) => {
  for (const act of a.actions) if (act.isKey()) await act.setState(s?.mic_muted ? 1 : 0);
});
refreshAll([scene], async (a, s) => {
  for (const act of a.actions) {
    if (!act.isKey()) continue;
    const settings = await act.getSettings<SceneSettings>();
    const idx = settings.index ?? 0;
    const active = settings.name
      ? s?.scenes[s.active_scene]?.toLowerCase() === settings.name.toLowerCase()
      : s?.active_scene === idx;
    await act.setState(active ? 1 : 0);
    const label = settings.name || s?.scenes[idx];
    if (label) await act.setTitle(label);
  }
});

client.start();
streamDeck.connect();
