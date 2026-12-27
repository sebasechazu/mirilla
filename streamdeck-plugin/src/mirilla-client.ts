import net from "node:net";
import { EventEmitter } from "node:events";
import type { Link } from "./textos.js";

export const PIPE_PATH = "\\\\.\\pipe\\mirilla-control";

export interface MirillaState {
  recording: boolean;
  streaming: boolean;
  paused: boolean;
  mic_muted: boolean;
  replaying: boolean;
  active_scene: number;
  scenes: string[];
}

export type MirillaCommand =
  | { cmd: "record" | "pause" | "stream" | "mic" | "replay" | "save_replay" | "screenshot" | "overlay" | "chat" | "controls" | "status" }
  | { cmd: "scene"; index?: number; name?: string };

/** Lo que tarda Mirilla en abrir el canal después de arrancar. Antes de eso no se la culpa. */
const STARTUP_MS = 6000;

/**
 * Cliente persistente al named pipe local de Mirilla (`\\.\pipe\mirilla-control`).
 * Se reconecta automáticamente cada 2 segundos si Mirilla todavía no está abierta.
 *
 * Avisa con `state` cuando llega un estado y con `link` cuando cambia la conexión.
 */
export class MirillaClient extends EventEmitter {
  private socket: net.Socket | null = null;
  private buffer = "";
  private reconnectTimer: NodeJS.Timeout | null = null;
  private tried = false;
  /** Si Mirilla está abierta, según Stream Deck; `null` mientras no lo dijo. */
  private appOpen: boolean | null = null;
  private appOpenedAt = 0;
  private lastLink: Link = "connecting";
  public state: MirillaState | null = null;

  public start(): void {
    this.connect();
  }

  public send(command: MirillaCommand): boolean {
    if (!this.socket || this.socket.destroyed) return false;
    this.socket.write(JSON.stringify(command) + "\n");
    return true;
  }

  public get link(): Link {
    if (this.state) return "ok";
    if (!this.tried) return "connecting";
    if (this.appOpen === null) return "unknown";
    if (!this.appOpen) return "closed";
    return Date.now() - this.appOpenedAt < STARTUP_MS ? "unknown" : "blocked";
  }

  /** Stream Deck avisa cuando Mirilla se abre y se cierra (`ApplicationsToMonitor` del manifest). */
  public setAppOpen(open: boolean): void {
    if (open && !this.appOpen) this.appOpenedAt = Date.now();
    this.appOpen = open;
    this.checkLink();
  }

  private checkLink(): void {
    const link = this.link;
    if (link === this.lastLink) return;
    this.lastLink = link;
    this.emit("link", link);
  }

  private connect(): void {
    if (this.socket) return;
    const sock = net.connect(PIPE_PATH);
    this.socket = sock;

    sock.on("connect", () => {
      this.buffer = "";
      this.send({ cmd: "status" });
    });

    sock.on("data", (chunk: Buffer) => {
      this.buffer += chunk.toString("utf8");
      let nl = this.buffer.indexOf("\n");
      while (nl !== -1) {
        const line = this.buffer.slice(0, nl).trim();
        this.buffer = this.buffer.slice(nl + 1);
        if (line) this.handleLine(line);
        nl = this.buffer.indexOf("\n");
      }
    });

    const cleanup = () => {
      if (this.socket === sock) {
        this.socket = null;
        this.state = null;
        this.tried = true;
        this.scheduleReconnect();
        this.checkLink();
      }
    };

    sock.on("error", cleanup);
    sock.on("close", cleanup);
  }

  private handleLine(line: string): void {
    try {
      const msg = JSON.parse(line) as { type?: string } & Partial<MirillaState>;
      if (msg.type === "state") {
        this.state = {
          recording: Boolean(msg.recording),
          streaming: Boolean(msg.streaming),
          paused: Boolean(msg.paused),
          mic_muted: Boolean(msg.mic_muted),
          replaying: Boolean(msg.replaying),
          active_scene: Number(msg.active_scene ?? 0),
          scenes: Array.isArray(msg.scenes) ? msg.scenes.map(String) : [],
        };
        this.checkLink();
        this.emit("state", this.state);
      }
    } catch {
      // Ignore malformed lines.
    }
  }

  private scheduleReconnect(): void {
    if (this.reconnectTimer) return;
    this.reconnectTimer = setTimeout(() => {
      this.reconnectTimer = null;
      this.connect();
    }, 2000);
  }
}
