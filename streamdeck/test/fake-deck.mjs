// A stand-in for the Stream Deck app: starts the built plugin the way the
// app does and lets tests place keys, press them and read what they show.

import { spawn } from "node:child_process";
import { once } from "node:events";
import { resolve } from "node:path";
import { WebSocketServer } from "ws";

const PLUGIN = resolve(import.meta.dirname, "../app.roguestudio.desktop.sdPlugin");
const DEVICE = "deck-1";

export async function startDeck({ ports, globalSettings = {} }) {
  const server = new WebSocketServer({ port: 0, host: "127.0.0.1" });
  await once(server, "listening");
  const info = {
    application: { font: "Inter", language: "en", platform: "windows", platformVersion: "10", version: "7.1.0.0" },
    colors: {},
    devicePixelRatio: 2,
    devices: [{ id: DEVICE, name: "Stream Deck", size: { columns: 5, rows: 3 }, type: 0 }],
    plugin: { uuid: "app.roguestudio.desktop", version: "0.1.0.0" },
  };
  const child = spawn(process.execPath, ["bin/plugin.js", "-port", String(server.address().port), "-pluginUUID", "plugin-1", "-registerEvent", "registerPlugin", "-info", JSON.stringify(info)], {
    cwd: PLUGIN,
    env: { ...process.env, ROGUE_STREAMDECK_PORTS: ports.join(",") },
    stdio: ["ignore", "pipe", "pipe"],
  });
  let output = "";
  child.stdout.on("data", (d) => (output += d));
  child.stderr.on("data", (d) => (output += d));

  const deck = { global: globalSettings, images: {}, events: [], inspector: null, output: () => output };
  const [socket] = await Promise.race([once(server, "connection"), once(child, "exit").then(() => Promise.reject(new Error(`the plugin stopped: ${output}`)))]);
  const send = (m) => socket.send(JSON.stringify(m));
  socket.on("message", (data) => {
    const m = JSON.parse(data.toString());
    deck.events.push(m);
    if (m.event === "getGlobalSettings") send({ event: "didReceiveGlobalSettings", id: m.id, payload: { settings: deck.global } });
    else if (m.event === "setGlobalSettings") deck.global = m.payload;
    else if (m.event === "setImage") deck.images[m.context] = decodeURIComponent(m.payload.image.replace("data:image/svg+xml,", ""));
    else if (m.event === "sendToPropertyInspector") deck.inspector = m.payload;
  });

  const keys = {};
  const event = (id, name, extra = {}) => send({ action: keys[id].action, context: id, device: DEVICE, event: name, payload: { controller: "Keypad", coordinates: { column: 0, row: 0 }, isInMultiAction: false, settings: keys[id].settings, state: 0, resources: {}, ...extra } });
  return Object.assign(deck, {
    place(id, kind, settings = {}) {
      keys[id] = { action: `app.roguestudio.desktop.${kind}`, settings };
      event(id, "willAppear");
    },
    configure(id, settings) {
      keys[id].settings = settings;
      event(id, "didReceiveSettings");
    },
    async press(id, ms = 30, extra = {}) {
      event(id, "keyDown", extra);
      await new Promise((r) => setTimeout(r, ms));
      event(id, "keyUp", extra);
    },
    inspect(id) {
      send({ action: keys[id].action, context: id, device: DEVICE, event: "propertyInspectorDidAppear" });
    },
    /** The words on a key. */
    text: (id) => [...(deck.images[id] ?? "").matchAll(/<text[^>]*>([^<]*)</g)].map((m) => m[1]).join(" "),
    alerts: (id) => deck.events.filter((e) => e.event === "showAlert" && e.context === id).length,
    oks: (id) => deck.events.filter((e) => e.event === "showOk" && e.context === id).length,
    async stop() {
      child.kill();
      socket.terminate();
      server.close();
      await once(child, "exit").catch(() => {});
    },
  });
}

/** Waits until `f` is truthy; fails with what was seen. */
export async function until(f, what = f.toString(), ms = 8000) {
  const end = Date.now() + ms;
  for (;;) {
    const v = await f();
    if (v) return v;
    if (Date.now() > end) throw new Error(`Timed out waiting for: ${what}`);
    await new Promise((r) => setTimeout(r, 30));
  }
}
