import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { newWidget, rgbaAlpha, rgbaToHex, toRgba } from "../features/overlays/widgets";
import { resizeBox, snapMove } from "../lib/boxes";
import { renderApp } from "../test/render";

const nav = () => within(screen.getByRole("navigation", { name: "Main" }));
const layers = () => within(screen.getByRole("list", { name: "Layers" }));

async function openOverlays(setup?: (db: ReturnType<typeof renderApp>["db"]) => void) {
  const r = renderApp({ engineReady: true });
  setup?.(r.db);
  await screen.findByRole("heading", { name: "Overview", level: 1 });
  await r.user.click(nav().getByRole("button", { name: /Overlays/ }));
  await screen.findByRole("heading", { name: "Overlays", level: 1 });
  return r;
}

async function createOverlay(r: Awaited<ReturnType<typeof openOverlays>>, name = "Main", template = "Chat + alerts") {
  await r.user.click(screen.getAllByRole("button", { name: "New overlay" })[0]);
  const dialog = within(await screen.findByRole("dialog", { name: "New overlay" }));
  expect(dialog.getByLabelText("Width")).toHaveValue(1920);
  await r.user.clear(dialog.getByLabelText("Name"));
  await r.user.type(dialog.getByLabelText("Name"), name);
  await r.user.click(dialog.getByRole("radio", { name: template }));
  await r.user.click(dialog.getByRole("button", { name: "Create" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
}

describe("overlay editor helpers", () => {
  it("converts colours with alpha", () => {
    const c = toRgba("#7c3aed", 128);
    expect(rgbaToHex(c)).toBe("#7c3aed");
    expect(rgbaAlpha(c)).toBe(128);
    expect(toRgba("#ffffff", 255)).toBe(0xffffffff);
  });

  it("snaps edges and centres to the canvas and other widgets", () => {
    const canvas = { width: 1920, height: 1080 };
    const other = { x: 100, y: 100, width: 200, height: 100 };
    const near = snapMove({ x: 304, y: 503, width: 100, height: 50 }, [other], canvas, 6);
    expect(near.box.x).toBe(300); // left edge to the other widget's right edge
    expect(near.guides.x).toEqual([300]);
    const centred = snapMove({ x: 912, y: 0, width: 100, height: 50 }, [], canvas, 6);
    expect(centred.box.x).toBe(910); // centre to canvas centre (960)
    const free = snapMove({ x: 500, y: 500, width: 10, height: 10 }, [], canvas, 0);
    expect(free.box).toEqual({ x: 500, y: 500, width: 10, height: 10 });
    expect(free.guides).toEqual({ x: [], y: [] });
  });

  it("resizes from any handle and never below 10 px", () => {
    const canvas = { width: 1920, height: 1080 };
    const start = { x: 100, y: 100, width: 200, height: 100 };
    expect(resizeBox(start, "se", 50, 20, [], canvas, 0).box).toEqual({ x: 100, y: 100, width: 250, height: 120 });
    expect(resizeBox(start, "nw", -50, -20, [], canvas, 0).box).toEqual({ x: 50, y: 80, width: 250, height: 120 });
    expect(resizeBox(start, "w", 500, 0, [], canvas, 0).box.width).toBe(10);
    expect(resizeBox(start, "e", 1617, 0, [], canvas, 6).box.width).toBe(1820); // right edge snaps to 1920
  });

  it("names new widgets uniquely and centres them", () => {
    const a = newWidget("goal", { width: 1920, height: 1080 }, [], "a");
    const b = newWidget("goal", { width: 1920, height: 1080 }, [a], "b");
    expect([a.name, b.name]).toEqual(["Goal", "Goal 2"]);
    expect(a.x + a.width / 2).toBe(960);
    const tiny = newWidget("chatBox", { width: 200, height: 100 }, []);
    expect(tiny.width).toBeLessThanOrEqual(160);
  });
});

describe("overlays page", () => {
  it("starts empty, creates from a template and lists the widgets", async () => {
    const r = await openOverlays();
    expect(screen.getByText(/No overlays yet/)).toBeInTheDocument();
    await createOverlay(r);
    expect(r.db.overlays.list).toHaveLength(1);
    expect(await layers().findByRole("button", { name: /^Chat box/ })).toBeInTheDocument();
    expect(layers().getByRole("button", { name: /^Alerts/ })).toBeInTheDocument();
    expect(screen.getByRole("navigation", { name: "Overlays" })).toHaveTextContent("1920 × 1080 · 2 widgets");
    expect(screen.getByText("Live preview unavailable")).toBeInTheDocument();
  });

  it("refuses a duplicate name", async () => {
    const r = await openOverlays();
    await createOverlay(r, "Main");
    await r.user.click(screen.getAllByRole("button", { name: "New overlay" })[0]);
    const dialog = within(await screen.findByRole("dialog", { name: "New overlay" }));
    await r.user.clear(dialog.getByLabelText("Name"));
    await r.user.type(dialog.getByLabelText("Name"), "main");
    await r.user.click(dialog.getByRole("button", { name: "Create" }));
    expect(await dialog.findByRole("alert")).toHaveTextContent(/already exists/);
  });

  it("adds a widget, edits it and saves automatically; shows save errors", async () => {
    const r = await openOverlays();
    await createOverlay(r, "Goals", "Blank");
    await r.user.click(screen.getByRole("button", { name: "Add widget" }));
    await r.user.click(within(await screen.findByRole("dialog", { name: "Add widget" })).getByRole("button", { name: /^Goal/ }));
    expect(await screen.findByRole("heading", { name: "Goal", level: 2 })).toBeInTheDocument();
    await waitFor(() => expect(r.db.overlays.list[0].widgets).toHaveLength(1));
    // Progress buttons update the saved widget.
    await r.user.click(screen.getByRole("button", { name: "+5" }));
    await waitFor(() => expect((r.db.overlays.list[0].widgets[0].kind as { current: number }).current).toBe(5));
    // A rejected change keeps the editor as typed and says why.
    const target = screen.getByLabelText("Target");
    fireEvent.change(target, { target: { value: "0" } });
    expect(await screen.findByText("This change could not be saved")).toBeInTheDocument();
    expect(screen.getByRole("status", { name: "Save status" })).toHaveTextContent("Not saved");
    fireEvent.change(target, { target: { value: "50" } });
    await waitFor(() => expect(screen.getByRole("status", { name: "Save status" })).toHaveTextContent("All changes saved"));
    expect((r.db.overlays.list[0].widgets[0].kind as { target: number }).target).toBe(50);
  });

  it("moves, deletes and undoes with the keyboard", async () => {
    const r = await openOverlays();
    await createOverlay(r, "Keys", "Chat + alerts");
    await r.user.click(await layers().findByRole("button", { name: /^Alerts/ }));
    const x0 = r.db.overlays.list[0].widgets[1].x;
    const canvas = screen.getByRole("application", { name: "Overlay canvas" });
    canvas.focus();
    await r.user.keyboard("{ArrowRight}{Shift>}{ArrowDown}{/Shift}");
    await waitFor(() => expect(r.db.overlays.list[0].widgets[1].x).toBe(x0 + 1));
    await r.user.keyboard("{Delete}");
    await waitFor(() => expect(r.db.overlays.list[0].widgets).toHaveLength(1));
    await r.user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(r.db.overlays.list[0].widgets).toHaveLength(2));
    expect(layers().getByRole("button", { name: /^Alerts/ })).toBeInTheDocument();
  });

  it("drags a widget on the canvas", async () => {
    const r = await openOverlays();
    await createOverlay(r, "Drag", "Blank");
    await r.user.click(screen.getByRole("button", { name: "Add widget" }));
    await r.user.click(within(await screen.findByRole("dialog", { name: "Add widget" })).getByRole("button", { name: /^Shape/ }));
    await waitFor(() => expect(r.db.overlays.list[0].widgets).toHaveLength(1));
    const before = r.db.overlays.list[0].widgets[0];
    const box = screen.getByTestId("widget-Shape");
    fireEvent.pointerDown(box, { clientX: 100, clientY: 100, button: 0 });
    fireEvent.pointerMove(window, { clientX: 150, clientY: 140, altKey: true });
    fireEvent.pointerUp(window);
    await waitFor(() => expect(r.db.overlays.list[0].widgets[0].x).not.toBe(before.x));
    const after = r.db.overlays.list[0].widgets[0];
    // The canvas is drawn at 800/1920 scale in tests: 50 px on screen = 120 canvas px.
    expect(after.x - before.x).toBe(120);
    expect(after.y - before.y).toBe(96);
  });

  it("hides, locks and reorders layers", async () => {
    const r = await openOverlays();
    await createOverlay(r, "Layers", "Chat + alerts");
    await r.user.click(await layers().findByRole("button", { name: "Hide Chat box" }));
    await waitFor(() => expect(r.db.overlays.list[0].widgets[0].visible).toBe(false));
    await r.user.click(layers().getByRole("button", { name: "Lock Alerts" }));
    await waitFor(() => expect(r.db.overlays.list[0].widgets[1].locked).toBe(true));
    await r.user.click(layers().getByRole("button", { name: "Move Alerts down" }));
    await waitFor(() => expect(r.db.overlays.list[0].widgets.map((w) => w.name)).toEqual(["Alerts", "Chat box"]));
  });

  it("sends test alerts to this overlay and shows the browser-source address", async () => {
    const r = await openOverlays((db) => {
      db.overlays.runtime.server = { port: 7470, base: "http://127.0.0.1:7470/overlay/", keyQuery: "key=abc" };
    });
    await createOverlay(r, "Alerts");
    await r.user.selectOptions(screen.getByLabelText("Alert to test"), "raid");
    await r.user.click(screen.getByRole("button", { name: "Test alert" }));
    await waitFor(() => expect(r.db.overlays.testAlerts).toEqual([[r.db.overlays.list[0].id, "raid"]]));
    const url = screen.getByLabelText("Browser source address") as HTMLInputElement;
    expect(url.value).toBe(`http://127.0.0.1:7470/overlay/${r.db.overlays.list[0].id}?key=abc`);
    expect(screen.getByTitle("Overlay preview")).toHaveAttribute("src", url.value);
    expect(screen.queryByText("Live preview unavailable")).not.toBeInTheDocument();
    await r.user.click(screen.getByRole("button", { name: "Clear alerts" }));
    await waitFor(() => expect(r.db.overlays.cleared).toBe(1));
  });

  it("edits alert text, kinds and the image from the file picker", async () => {
    const r = await openOverlays((db) => {
      db.overlays.nextPick = "/home/me/logo.png";
    });
    await createOverlay(r, "Alert text");
    await r.user.click(await layers().findByRole("button", { name: /^Alerts/ }));
    await r.user.click(screen.getByRole("checkbox", { name: "Raids" }));
    await r.user.type(screen.getByRole("textbox", { name: "Follows" }), "Welcome {{user}!");
    await r.user.click(screen.getByRole("button", { name: "Choose image (optional)" }));
    await waitFor(() => {
      const k = r.db.overlays.list[0].widgets[1].kind;
      if (k.type !== "alerts") throw new Error("not alerts");
      expect(k.kinds).not.toContain("raid");
      expect(k.templates.follow).toBe("Welcome {user}!");
      expect(k.imagePath).toBe("/home/me/logo.png");
    });
  });

  it("duplicates and deletes overlays; refuses to delete one a scene uses", async () => {
    const r = await openOverlays();
    await createOverlay(r, "Main");
    await r.user.click(screen.getByRole("button", { name: "Duplicate Main" }));
    const dlg = within(await screen.findByRole("dialog", { name: "Duplicate overlay" }));
    expect(dlg.getByLabelText("Name")).toHaveValue("Main copy");
    await r.user.click(dlg.getByRole("button", { name: "Duplicate" }));
    await waitFor(() => expect(r.db.overlays.list.map((o) => o.name).sort()).toEqual(["Main", "Main copy"]));
    // Put "Main" in a scene, then try to delete it.
    const main = r.db.overlays.list.find((o) => o.name === "Main")!;
    r.db.collections[0].scenes[0].items.push({ ...structuredClone(r.db.collections[0].scenes[0].items[0] ?? {}), id: "it-ov", name: "My overlay", source: { kind: "overlay", overlayId: main.id } } as never);
    await r.user.click(screen.getByRole("button", { name: "Delete Main" }));
    await r.user.click(within(await screen.findByRole("dialog", { name: "Delete overlay?" })).getByRole("button", { name: "Delete" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(/used in Scene 1 › My overlay/);
    await r.user.click(screen.getByRole("button", { name: "Cancel" }));
    await r.user.click(screen.getByRole("button", { name: "Delete Main copy" }));
    await r.user.click(within(await screen.findByRole("dialog", { name: "Delete overlay?" })).getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(r.db.overlays.list.map((o) => o.name)).toEqual(["Main"]));
  });
});

describe("overlays in Studio", () => {
  it("adds an overlay as a scene source and links back to the editor", async () => {
    const r = await openOverlays();
    await createOverlay(r, "Stream overlay");
    await r.user.click(nav().getByRole("button", { name: /Studio/ }));
    await r.user.click(await screen.findByRole("button", { name: "Add source" }));
    const dlg = within(await screen.findByRole("dialog", { name: "Add source" }));
    await r.user.selectOptions(dlg.getByLabelText("Type"), "overlay");
    expect(await dlg.findByLabelText("Overlay")).toHaveDisplayValue("Stream overlay (1920 × 1080)");
    await r.user.click(dlg.getByRole("button", { name: "Add" }));
    await waitFor(() => {
      const items = r.db.collections[0].scenes[0].items;
      const it = items[items.length - 1];
      expect(it.source).toEqual({ kind: "overlay", overlayId: r.db.overlays.list[0].id });
      expect(it.name).toBe("Stream overlay");
    });
    expect(await screen.findByText('Shows the overlay "Stream overlay".')).toBeInTheDocument();
    await r.user.click(screen.getByRole("button", { name: "Edit overlay" }));
    expect(await screen.findByRole("heading", { name: "Overlays", level: 1 })).toBeInTheDocument();
  });

  it("explains how to make an overlay when there is none", async () => {
    const r = await openOverlays();
    await r.user.click(nav().getByRole("button", { name: /Studio/ }));
    await r.user.click(await screen.findByRole("button", { name: "Add source" }));
    const dlg = within(await screen.findByRole("dialog", { name: "Add source" }));
    await r.user.selectOptions(dlg.getByLabelText("Type"), "overlay");
    expect(await dlg.findByText("No overlays yet")).toBeInTheDocument();
    await r.user.click(dlg.getByRole("button", { name: "Create one on the Overlays page" }));
    expect(await screen.findByRole("heading", { name: "Overlays", level: 1 })).toBeInTheDocument();
  });
});
