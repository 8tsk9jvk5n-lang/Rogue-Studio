// The connection to Rogue Studio on this computer: finds its port, pairs
// once, keeps the state current and reconnects by itself.

import { randomUUID } from "node:crypto";
import WebSocket from "ws";

export const PROTOCOL = 1;
const FIRST_PORT = 7470;
const PORTS = 20;

export class Link {
  status = "closed"; // closed | pairing | denied | update | ready
  code = "";
  state = null;
  #ws = null;
  #port = null;
  #waiting = new Map();
  #seq = 0;
  #timer = null;
  #stopped = false;

  /**
   * @param {{ load(): Promise<object>, save(v: object): Promise<void>, onChange(): void, log(m: string): void, ports?: number[], retryMs?: number }} o
   */
  constructor(o) {
    this.o = o;
    this.ports = o.ports ?? Array.from({ length: PORTS }, (_, i) => FIRST_PORT + i);
  }

  async start() {
    this.settings = (await this.o.load()) ?? {};
    if (!this.settings.clientId) {
      this.settings = { ...this.settings, clientId: randomUUID() };
      await this.o.save(this.settings);
    }
    void this.#connect();
  }

  stop() {
    this.#stopped = true;
    clearTimeout(this.#timer);
    this.#ws?.terminate();
  }

  /** After "Not allowed": ask again (a key was pressed). */
  retry() {
    if (this.status === "ready" || this.status === "pairing") return;
    clearTimeout(this.#timer);
    if (!this.#ws) void this.#connect();
  }

  #set(status, code = "") {
    if (this.status === status && this.code === code) return;
    this.status = status;
    this.code = code;
    this.o.onChange();
  }

  #open(port) {
    return new Promise((ok) => {
      const ws = new WebSocket(`ws://127.0.0.1:${port}/streamdeck`, { handshakeTimeout: 1500, maxPayload: 1 << 20 });
      ws.once("open", () => ok(ws));
      ws.once("error", () => ok(null));
    });
  }

  async #connect() {
    // The last good port first: usually the only try.
    const order = this.#port ? [this.#port, ...this.ports.filter((p) => p !== this.#port)] : this.ports;
    let ws = null;
    for (const p of order) {
      if (this.#stopped) return;
      ws = await this.#open(p);
      if (ws) {
        this.#port = p;
        break;
      }
    }
    if (!ws) return this.#later();
    this.#ws = ws;
    let alive = true;
    const beat = setInterval(() => {
      if (!alive) return ws.terminate();
      alive = false;
      ws.ping();
    }, 15_000);
    ws.on("pong", () => (alive = true));
    ws.on("message", (data) => {
      alive = true;
      let m;
      try {
        m = JSON.parse(data.toString());
      } catch {
        return;
      }
      void this.#message(m);
    });
    ws.on("error", () => {});
    ws.on("close", () => {
      clearInterval(beat);
      this.#ws = null;
      this.state = null;
      for (const f of this.#waiting.values()) f({ ok: false, error: "Rogue Studio closed." });
      this.#waiting.clear();
      if (this.#stopped) return;
      // A refusal stays until a key is pressed.
      if (this.status === "denied" || this.status === "update") return;
      this.#set("closed");
      this.#later();
    });
    ws.send(JSON.stringify({ type: "hello", protocol: PROTOCOL, id: this.settings.clientId, name: this.o.name ?? "Stream Deck", token: this.settings.token }));
  }

  #later() {
    if (this.#stopped) return;
    clearTimeout(this.#timer);
    this.#timer = setTimeout(() => void this.#connect(), this.o.retryMs ?? 3000);
  }

  async #message(m) {
    switch (m.type) {
      case "pairing":
        return this.#set("pairing", m.code);
      case "paired":
        this.settings = { ...this.settings, token: m.token };
        return this.o.save(this.settings);
      case "denied":
        return this.#set("denied");
      case "removed":
        this.settings = { ...this.settings, token: undefined };
        await this.o.save(this.settings);
        return this.#set("denied");
      case "update":
        this.o.log(m.message);
        return this.#set("update");
      case "state":
        this.state = m;
        this.status = "ready";
        return this.o.onChange();
      case "done":
        this.#waiting.get(m.id)?.(m);
        return this.#waiting.delete(m.id);
    }
  }

  /** Asks Rogue Studio to do something. Resolves to `{ ok, error }`. */
  do(what) {
    if (this.status !== "ready" || !this.#ws) return Promise.resolve({ ok: false, error: "Rogue Studio isn't connected." });
    const id = ++this.#seq;
    return new Promise((ok) => {
      const t = setTimeout(() => {
        this.#waiting.delete(id);
        ok({ ok: false, error: "Rogue Studio didn't answer." });
      }, 15_000);
      this.#waiting.set(id, (m) => {
        clearTimeout(t);
        ok(m);
      });
      this.#ws.send(JSON.stringify({ type: "do", id, do: what }));
    });
  }
}
