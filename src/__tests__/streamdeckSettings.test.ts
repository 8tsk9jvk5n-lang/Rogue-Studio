// The key settings page inside the Stream Deck app (streamdeck/…/ui), run as
// it is with a stand-in for the app's websocket.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { afterEach, describe, expect, it, vi } from "vitest";

const UI = resolve(import.meta.dirname, "../../streamdeck/app.roguestudio.desktop.sdPlugin/ui");
type Sent = { event: string; payload?: Record<string, unknown> };

function openPage(kind: string, settings: Record<string, unknown> = {}) {
  const html = readFileSync(resolve(UI, `${kind}.html`), "utf8");
  document.body.innerHTML = html.slice(html.indexOf("<div"), html.indexOf("<script"));
  document.body.dataset.kind = kind;
  const sent: Sent[] = [];
  const socket = { send: (m: string) => sent.push(JSON.parse(m)), onopen: () => {}, onmessage: (_: { data: string }) => {} };
  vi.stubGlobal("WebSocket", function () { return socket; });
  new Function(readFileSync(resolve(UI, "ui.js"), "utf8"))();
  (window as unknown as { connectElgatoStreamDeckSocket: (...a: unknown[]) => void }).connectElgatoStreamDeckSocket(1, "ctx", "registerPropertyInspector", "{}", JSON.stringify({ action: `app.roguestudio.desktop.${kind}`, payload: { settings } }));
  socket.onopen();
  const options = (o: Record<string, unknown>) => socket.onmessage({ data: JSON.stringify({ event: "sendToPropertyInspector", payload: { event: "options", status: "ready", scenes: [], workflows: [], sources: [], vars: [], ...o } }) });
  const change = (id: string, value: string) => {
    const e = document.getElementById(id) as HTMLInputElement;
    e.value = value;
    e.dispatchEvent(new Event("change"));
  };
  return { sent, options, change, saved: () => sent.filter((m) => m.event === "setSettings").at(-1)?.payload };
}

afterEach(() => vi.unstubAllGlobals());

describe("Stream Deck key settings", () => {
  it("offers the scenes and saves the choice", () => {
    const p = openPage("scene");
    expect(p.sent.map((m) => m.event)).toEqual(["registerPropertyInspector", "sendToPlugin"]);
    p.options({ scenes: [{ id: "s1", name: "Gameplay" }, { id: "s2", name: "<b>BRB</b>" }] });
    expect([...document.querySelectorAll("#f-sceneId option")].map((o) => o.textContent)).toEqual(["Choose…", "Gameplay", "<b>BRB</b>"]);
    p.change("f-sceneId", "s2");
    expect(p.saved()).toEqual({ sceneId: "s2" });
  });

  it("hides the amount of a key that only shows its variable", () => {
    const p = openPage("variable", { name: "deaths", op: "add" });
    p.options({ vars: ["deaths", "wins"] });
    expect(document.getElementById("f-holdValue")).not.toBeNull();
    p.change("f-op", "show");
    expect(p.saved()).toEqual({ name: "deaths", op: "show" });
    expect(document.getElementById("f-value")).toBeNull();
  });

  it("keeps a source chosen from another scene, and explains why lists are empty", () => {
    const p = openPage("mute", { sourceId: "i2" });
    p.options({ status: "closed" });
    expect(document.getElementById("status")!.textContent).toContain("Rogue Studio isn't open");
    expect((document.getElementById("f-sourceId") as HTMLSelectElement).selectedOptions[0].textContent).toBe("(saved choice)");
    p.options({ sources: [{ id: "i1", ids: ["i1", "i2"], name: "Mic" }] });
    expect((document.getElementById("f-sourceId") as HTMLSelectElement).selectedOptions[0].textContent).toBe("Mic");
    expect(document.getElementById("status")!.hidden).toBe(true);
    p.options({ status: "pairing", code: "4821" });
    expect(document.getElementById("status")!.textContent).toContain("4821");
  });
});
