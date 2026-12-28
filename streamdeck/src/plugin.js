// The Rogue Studio plugin for the Elgato Stream Deck app.

import streamDeck, { SingletonAction } from "@elgato/streamdeck";
import { face } from "./draw.js";
import { Link } from "./link.js";
import { HOLD_MS, hasHold, request } from "./press.js";

const KINDS = ["golive", "record", "scene", "workflow", "mute", "variable", "replay", "heartrate"];
const PREFIX = "app.roguestudio.desktop.";

/** Keys on screen: id → { action, kind, settings, shown }. */
const keys = new Map();
let inspector = null;

const testPorts = process.env.ROGUE_STREAMDECK_PORTS?.split(",").map(Number);
const link = new Link({
  load: () => streamDeck.settings.getGlobalSettings(),
  save: (v) => streamDeck.settings.setGlobalSettings(v),
  log: (m) => streamDeck.logger.info(m),
  ports: testPorts,
  retryMs: testPorts ? 200 : undefined,
  onChange: () => {
    for (const id of keys.keys()) draw(id);
    sendOptions();
  },
});

function draw(id) {
  const k = keys.get(id);
  if (!k) return;
  const svg = face(k.kind, k.settings, link);
  if (svg === k.shown) return;
  k.shown = svg;
  k.action.setImage(`data:image/svg+xml,${encodeURIComponent(svg)}`).catch(() => {});
}

// Running clocks.
setInterval(() => {
  if (!link.state?.live && !link.state?.recording) return;
  for (const [id, k] of keys) if (k.kind === "golive" || k.kind === "record") draw(id);
}, 500);

/** The lists the key's settings choose from. */
function sendOptions() {
  if (!inspector) return;
  const st = link.state;
  const data = {
    event: "options",
    status: link.status,
    code: link.code,
    scenes: st?.scenes ?? [],
    workflows: st?.workflows ?? [],
    sources: (st?.sources ?? []).map((s) => ({ id: s.ids[0], ids: s.ids, name: s.name })),
    vars: Object.keys(st?.vars ?? {}),
  };
  streamDeck.ui.sendToPropertyInspector(data).catch(() => {});
}

async function send(action, kind, what, quiet) {
  if (what === null) return;
  const r = what instanceof Error ? { ok: false, error: what.message } : await link.do(what);
  if (!r.ok) {
    streamDeck.logger.warn(`${kind}: ${r.error}`);
    return action.showAlert();
  }
  if (!quiet) await action.showOk();
}

class Key extends SingletonAction {
  #holds = new Map();

  constructor(kind) {
    super();
    this.kind = kind;
    this.manifestId = PREFIX + kind;
  }

  onWillAppear(ev) {
    if (!ev.action.isKey()) return;
    keys.set(ev.action.id, { action: ev.action, kind: this.kind, settings: ev.payload.settings, shown: null });
    draw(ev.action.id);
  }
  onWillDisappear(ev) {
    keys.delete(ev.action.id);
    clearTimeout(this.#holds.get(ev.action.id));
    this.#holds.delete(ev.action.id);
  }
  onDidReceiveSettings(ev) {
    const k = keys.get(ev.action.id);
    if (!k) return;
    k.settings = ev.payload.settings;
    draw(ev.action.id);
  }

  async onKeyDown(ev) {
    const { action, payload } = ev;
    if (link.status === "denied" || link.status === "closed") link.retry();
    if (link.status !== "ready") return link.status === "pairing" ? undefined : action.showAlert();
    const s = payload.settings ?? {};
    // Only actions that change nothing visible on the key confirm with a tick.
    const quiet = !["workflow", "replay"].includes(this.kind);
    if (payload.isInMultiAction) return send(action, this.kind, request(this.kind, s, link.state, { multi: true }), true);
    if (!hasHold(this.kind, s, link.state)) return send(action, this.kind, request(this.kind, s, link.state), quiet);
    this.#holds.set(
      action.id,
      setTimeout(() => {
        this.#holds.delete(action.id);
        if (link.state) void send(action, this.kind, request(this.kind, s, link.state, { held: true }), false);
      }, HOLD_MS),
    );
  }

  onKeyUp(ev) {
    const t = this.#holds.get(ev.action.id);
    if (t === undefined) return;
    clearTimeout(t);
    this.#holds.delete(ev.action.id);
    if (link.state) return send(ev.action, this.kind, request(this.kind, ev.payload.settings ?? {}, link.state), true);
  }

  onPropertyInspectorDidAppear(ev) {
    inspector = ev.action.id;
    sendOptions();
  }
  onPropertyInspectorDidDisappear(ev) {
    if (inspector === ev.action.id) inspector = null;
  }
  onSendToPlugin(ev) {
    if (ev.payload?.event === "options") {
      inspector = ev.action.id;
      if (link.status === "denied") link.retry();
      sendOptions();
    }
  }
}

for (const kind of KINDS) streamDeck.actions.registerAction(new Key(kind));
await streamDeck.connect();
await link.start();
