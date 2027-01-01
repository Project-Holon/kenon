// The live preview (app live.rs, eidos docs/preview-serve.md): one eidos
// without a window for as long as the page is open. Commands wait for their
// answer, and of several waiting for the same thing only the newest goes.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

type Json = Record<string, unknown>;
interface Waiting {
  key: string;
  command: Json;
  text?: string;
  done: (r: { ok: boolean; error?: string }) => void;
}

export class Live {
  state = $state<"off" | "starting" | "ready" | "failed">("off");
  why = $state("");
  /// The commands this eidos knows.
  knows = $state<string[]>([]);
  /// The animation's frame in the picture on screen; null: none plays.
  frame = $state<number | null>(null);
  ended = $state<number | null>(null);
  error = $state<{ text: string; line: number | null } | null>(null);
  busy = $state(false);
  /// When each line of the script ran: line to its first and last frame.
  ran = $state.raw(new Map<number, [number, number]>());

  #run = "";
  #next = 1;
  #queue: Waiting[] = [];
  #sent: (Waiting & { id: number }) | null = null;
  #lines = new Map<number, number>();
  #seen = 0;
  #off: (() => void) | null = null;
  #raf = 0;
  #reading = false;
  canvas: HTMLCanvasElement | null = null;

  /// With two screens eidos draws both DS screens side by side, and the left
  /// half, the battle, is shown.
  #half = false;

  async start(oneScreen: boolean, sound: boolean) {
    this.#half = !oneScreen;
    const [width, height] = oneScreen ? [960, 540] : [1440, 540];
    this.state = "starting";
    this.why = "";
    this.#seen = 0;
    this.#queue = [];
    this.#sent = null;
    try {
      this.#off ??= await listen<{ run: string; line: string | null; why: string | null }>("live", (e) => {
        // The first lines can come before the start answers.
        if (this.#run && e.payload.run !== this.#run) return;
        if (e.payload.line === null) this.#ended(e.payload.why);
        else this.#hear(e.payload.line);
      });
      this.#run = "";
      this.#run = await invoke<string>("live_start", { width, height, oneScreen, sound });
      this.#draw();
    } catch (e) {
      this.state = "failed";
      this.why = String(e);
    }
  }
  stop() {
    cancelAnimationFrame(this.#raf);
    this.#off?.();
    this.#off = null;
    this.state = "off";
    this.#run = "stopped";
    invoke("live_stop").catch(() => {});
  }
  #ended(why: string | null) {
    cancelAnimationFrame(this.#raf);
    this.state = "failed";
    this.why = why ?? "The preview ended.";
    for (const w of [...this.#queue, ...(this.#sent ? [this.#sent] : [])]) w.done({ ok: false, error: this.why });
    this.#queue = [];
    this.#sent = null;
    this.busy = false;
  }

  can = (command: string) => this.state === "ready" && this.knows.includes(command);

  /// Sends a command. One of the same kind that still waits is replaced.
  send(command: Json, key = String(command.do), text?: string): Promise<{ ok: boolean; error?: string }> {
    if (!this.can(String(command.do))) return Promise.resolve({ ok: false });
    return new Promise((done) => {
      const old = this.#queue.findIndex((w) => w.key === key);
      const w = { key, command, text, done };
      if (old >= 0) {
        this.#queue[old].done({ ok: false });
        this.#queue[old] = w;
      } else this.#queue.push(w);
      this.#go();
    });
  }
  play = (text: string, move: number, variant: number, from: number) => this.send({ do: "play", move, variant, from }, "play", text);

  async #go() {
    if (this.#sent || !this.#queue.length) return;
    const w = { ...this.#queue.shift()!, id: this.#next++ };
    this.#sent = w;
    this.busy = true;
    const command = { ...w.command, id: w.id };
    try {
      if (w.text === undefined) await invoke("live_send", { command });
      else {
        const lines = await invoke<[number, number][]>("live_play", { text: w.text, command });
        this.#lines = new Map(lines);
        this.ran = new Map();
        this.ended = null;
        this.error = null;
      }
    } catch (e) {
      this.#answer(w.id, { ok: false, error: String(e) });
    }
  }
  #answer(id: unknown, r: { ok: boolean; error?: string }) {
    const w = this.#sent;
    if (!w || w.id !== id) return;
    this.#sent = null;
    this.busy = this.#queue.length > 0;
    w.done(r);
    this.#go();
  }
  #hear(line: string) {
    let m: Json;
    try {
      m = JSON.parse(line);
    } catch {
      return;
    }
    if ("ok" in m) return this.#answer(m.id, { ok: m.ok === true, error: m.error as string | undefined });
    const at = this.#lines.get(Number(m.at));
    switch (m.event) {
      case "ready":
        this.knows = (m.commands as string[]) ?? [];
        this.state = "ready";
        break;
      case "command":
        if (at !== undefined) this.ran = new Map(this.ran).set(at, [Number(m.frame), Number(m.end)]);
        break;
      case "ended":
        this.ended = Number(m.frames);
        break;
      case "error":
        this.error = { text: String(m.text), line: at ?? null };
        break;
    }
  }

  // The newest picture, once a screen refresh, never two at a time.
  #draw = () => {
    this.#raf = requestAnimationFrame(this.#draw);
    if (this.#reading || !this.canvas) return;
    this.#reading = true;
    invoke<ArrayBuffer>("live_picture", { seen: this.#seen })
      .then((b) => {
        if (b.byteLength < 16 || !this.canvas) return;
        const [number, w, h, frame] = new Uint32Array(b, 0, 4);
        this.#seen = number;
        const shown = this.#half ? w / 2 : w;
        if (this.canvas.width !== shown || this.canvas.height !== h) {
          this.canvas.width = shown;
          this.canvas.height = h;
        }
        this.canvas.getContext("2d")!.putImageData(new ImageData(new Uint8ClampedArray(b, 16, w * h * 4), w, h), 0, 0);
        this.frame = frame === 0xffffffff ? null : frame;
      })
      .catch(() => {})
      .finally(() => (this.#reading = false));
  };
}
