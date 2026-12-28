// @vitest-environment node
// The Stream Deck plugin: its drawing and key logic, and the built plugin
// (streamdeck/) running against stand-ins for the Stream Deck app and for
// Rogue Studio. `npm run streamdeck` builds it.
import { readFileSync } from "node:fs";
import { once } from "node:events";
import { resolve } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import { WebSocketServer, type WebSocket } from "ws";
// @ts-expect-error plain JavaScript, shipped as is
import { clock, face, wrap } from "../../streamdeck/src/draw.js";
// @ts-expect-error plain JavaScript, shipped as is
import { hasHold, request } from "../../streamdeck/src/press.js";
// @ts-expect-error plain JavaScript test helper
import { startDeck, until } from "../../streamdeck/test/fake-deck.mjs";

const state = {
  type: "state",
  live: false,
  liveSince: null as number | null,
  recording: false,
  recordingSince: null as number | null,
  scene: "s1",
  scenes: [{ id: "s1", name: "Gameplay" }, { id: "s2", name: "Be right back" }],
  sources: [{ ids: ["i1", "i2"], name: "Mic", muted: false }],
  workflows: [{ id: "w1", name: "Hype" }],
  vars: { deaths: "7" } as Record<string, string>,
  heartRate: null as number | null,
};

describe("key logic", () => {
  it("never ends a stream with a short press unless told to", () => {
    const live = { ...state, live: true };
    expect(request("golive", {}, state)).toEqual({ action: "goLive" });
    expect(request("golive", {}, live)).toBeNull();
    expect(hasHold("golive", {}, live)).toBe(true);
    expect(request("golive", {}, live, { held: true })).toEqual({ action: "endStream" });
    expect(request("golive", { confirmEnd: "no" }, live)).toEqual({ action: "endStream" });
    expect(request("golive", { mode: "on" }, live, { held: true })).toBeNull();
    expect(request("golive", { mode: "off" }, live, { multi: true })).toEqual({ action: "endStream" });
  });

  it("maps the other keys", () => {
    expect(request("record", {}, state)).toEqual({ action: "startRecording" });
    expect(request("record", { mode: "off" }, state)).toBeNull();
    expect(request("mute", { sourceId: "i2" }, state)).toEqual({ action: "mute", ids: ["i1", "i2"], muted: "toggle" });
    expect(request("variable", { name: "deaths" }, state)).toEqual({ action: "setVariable", name: "deaths", op: "add", value: "1" });
    expect(request("variable", { name: "deaths", holdValue: "0" }, state, { held: true })).toEqual({ action: "setVariable", name: "deaths", op: "set", value: "0" });
    expect(request("variable", { name: "deaths", op: "show" }, state)).toBeNull();
    expect(request("scene", {}, state)).toBeInstanceOf(Error);
  });

  it("draws clocks, long names and unsafe text", () => {
    expect([clock(0), clock(754_000), clock(3_723_000)]).toEqual(["00:00", "12:34", "1:02:03"]);
    expect(wrap("Be right back everyone now")).toEqual(["Be right", "back everyo…"]);
    const link = { status: "ready", state: { ...state, scenes: [{ id: "s1", name: '<script>"&' }] } };
    expect(face("scene", { sceneId: "s1" }, link)).toContain("&lt;script&gt;&quot;&amp;");
    expect(face("scene", { sceneId: "gone" }, link)).toContain("Scene is");
  });
});

describe("the built plugin", () => {
  const cleanup: (() => unknown)[] = [];
  afterEach(async () => {
    for (const f of cleanup.splice(0).reverse()) await f();
  });

  async function studio(onHello: (hello: Record<string, unknown>, ws: WebSocket) => void) {
    const server = new WebSocketServer({ port: 0, host: "127.0.0.1", path: "/streamdeck" });
    await once(server, "listening");
    const done: Record<string, unknown>[] = [];
    const s = { port: (server.address() as { port: number }).port, done, ws: null as WebSocket | null, fail: false, origin: undefined as string | undefined, send: (m: unknown) => s.ws!.send(JSON.stringify(m)) };
    server.on("connection", (ws, req) => {
      s.ws = ws;
      s.origin = req.headers.origin;
      ws.on("message", (d) => {
        const m = JSON.parse(d.toString());
        if (m.type === "hello") onHello(m, ws);
        else if (m.type === "do") {
          done.push(m.do);
          ws.send(JSON.stringify({ type: "done", id: m.id, ok: !s.fail, error: s.fail ? "No destination is switched on." : null }));
        }
      });
    });
    cleanup.push(() => {
      for (const c of server.clients) c.terminate();
      return new Promise((r) => server.close(r));
    });
    return s;
  }

  it("pairs once, shows the state on the keys and does what they ask", async () => {
    let token: unknown = "unset";
    const s = await studio((hello, ws) => {
      token = hello.token;
      expect(hello.protocol).toBe(1);
      ws.send(JSON.stringify(hello.token ? state : { type: "pairing", code: "4821" }));
    });
    const deck = await startDeck({ ports: [s.port] });
    cleanup.push(deck.stop);
    deck.place("live", "golive");
    deck.place("deaths", "variable", { name: "deaths", holdValue: "0" });
    deck.place("scene", "scene", { sceneId: "s2" });
    deck.place("mic", "mute", { sourceId: "i2" });
    deck.place("flow", "workflow", { workflowId: "w1" });
    deck.place("heart", "heartrate");
    await until(() => deck.text("live") === "4821 Allow in Rogue Studio", "the pairing code on a key");
    expect(token).toBeUndefined();
    expect(s.origin).toBeUndefined();

    s.send({ type: "paired", token: "tok" });
    s.send(state);
    await until(() => deck.text("live") === "Go Live", "the key after pairing");
    await until(() => deck.global.token === "tok", "the saved token");
    expect(deck.text("deaths")).toBe("7 deaths");
    expect(deck.text("scene")).toBe("Be right back");
    expect(deck.text("heart")).toBe("No heart rate");

    await deck.press("deaths");
    await deck.press("deaths", 1000);
    await deck.press("scene");
    await deck.press("mic");
    await deck.press("flow");
    await deck.press("live");
    await until(() => s.done.length === 6, "six requests");
    expect(s.done).toEqual([
      { action: "setVariable", name: "deaths", op: "add", value: "1" },
      { action: "setVariable", name: "deaths", op: "set", value: "0" },
      { action: "switchScene", sceneId: "s2" },
      { action: "mute", ids: ["i1", "i2"], muted: "toggle" },
      { action: "runWorkflow", workflowId: "w1" },
      { action: "goLive" },
    ]);
    await until(() => deck.oks("flow") === 1, "a tick on the workflow key");

    s.send({ ...state, live: true, liveSince: Date.now() - 65_000, heartRate: 128, sources: [{ ids: ["i1", "i2"], name: "Mic", muted: true }], vars: { deaths: "8" } });
    await until(() => /^01:0\d$/.test(deck.text("live")), "the live clock");
    expect([deck.text("deaths"), deck.text("heart")]).toEqual(["8 deaths", "128 bpm"]);
    expect(deck.images.mic).toContain("#ef4444");
    await deck.press("live"); // too short to end the stream
    await deck.press("live", 1000);
    await until(() => s.done.length === 7, "one more request");
    expect(s.done[6]).toEqual({ action: "endStream" });

    s.fail = true;
    await deck.press("flow");
    await until(() => deck.alerts("flow") === 1, "a warning on the key");

    // The settings page gets the lists to choose from.
    deck.inspect("scene");
    await until(() => deck.inspector?.scenes?.length === 2, "the scene list");
    expect(deck.inspector).toMatchObject({ status: "ready", vars: ["deaths"], sources: [{ id: "i1", name: "Mic" }] });

    // Rogue Studio restarts: the key says so, then recovers without asking again.
    s.ws!.terminate();
    await until(() => deck.text("live") === "Open Rogue Studio" || deck.text("live") === "Go Live", "the restart");
    await until(() => deck.text("live") === "Go Live", "the reconnection");
    expect(token).toBe("tok");
  }, 30_000);

  it("stays quiet after a refusal until a key is pressed", async () => {
    let hellos = 0;
    const s = await studio((_h, ws) => {
      hellos++;
      ws.send(JSON.stringify({ type: "denied" }));
      ws.close();
    });
    const deck = await startDeck({ ports: [s.port] });
    cleanup.push(deck.stop);
    deck.place("live", "golive");
    await until(() => deck.text("live").startsWith("Press to ask"), "the refusal");
    await new Promise((r) => setTimeout(r, 800));
    expect(hellos).toBe(1);
    await deck.press("live");
    await until(() => hellos === 2, "asking again");
  }, 20_000);
});

describe("the packaged file", () => {
  it("has the app's version and only actions the plugin implements", () => {
    const root = resolve(import.meta.dirname, "../..");
    const manifest = JSON.parse(readFileSync(resolve(root, "streamdeck/app.roguestudio.desktop.sdPlugin/manifest.json"), "utf8"));
    const { version } = JSON.parse(readFileSync(resolve(root, "package.json"), "utf8"));
    expect(manifest.Version).toBe(`${version}.0`);
    const source = readFileSync(resolve(root, "streamdeck/src/plugin.js"), "utf8");
    for (const a of manifest.Actions) expect(source).toContain(`"${a.UUID.split(".").pop()}"`);
  });
});
