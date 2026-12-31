import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { fileTitle } from "../features/studio/FileField";
import { boxOf, contains, isUpright, moved, resized, unfit } from "../features/studio/geometry";
import { blocks, drop, freeFolderName, intoNewFolder, step } from "../features/studio/layers";
import type { PlacedLayer, Transform } from "../lib/types";
import { renderApp } from "../test/render";

/** "a b/F c/F d" → layers, top first. */
const list = (s: string): PlacedLayer[] => s.split(" ").map((x) => ({ id: x.split("/")[0], folder: x.split("/")[1] ?? null }));
const show = (l: PlacedLayer[]) => l.map((x) => (x.folder ? `${x.id}/${x.folder}` : x.id)).join(" ");

describe("order and folders", () => {
  const l = list("a b/F c/F d e/G");

  it("groups neighbours in one folder", () => {
    expect(blocks(l).map((b) => b.ids.join(""))).toEqual(["a", "bc", "d", "e"]);
  });

  it("steps layers up and down, in and out of folders", () => {
    expect(show(step(l, { layer: "a" }, 1))).toBe("a/F b/F c/F d e/G");
    expect(show(step(l, { layer: "b" }, 1))).toBe("a c/F b/F d e/G");
    expect(show(step(l, { layer: "b" }, -1))).toBe("a b c/F d e/G");
    expect(show(step(l, { layer: "e" }, 1))).toBe("a b/F c/F d e");
    expect(show(step(l, { layer: "a" }, -1))).toBe(show(l));
    expect(show(step(l, { folder: "F" }, 1))).toBe("a d b/F c/F e/G");
    expect(show(step(l, { folder: "G" }, 1))).toBe(show(l));
  });

  it("drops a layer beside another, into a folder, above a folder and at the end", () => {
    expect(show(drop(l, { layer: "d" }, { at: "before", layer: "a" }))).toBe("d a b/F c/F e/G");
    expect(show(drop(l, { layer: "d" }, { at: "after", layer: "b" }))).toBe("a b/F d/F c/F e/G");
    expect(show(drop(l, { layer: "a" }, { at: "into", folder: "G" }))).toBe("b/F c/F d a/G e/G");
    expect(show(drop(l, { layer: "e" }, { at: "before", folder: "F" }))).toBe("a e b/F c/F d");
    expect(show(drop(l, { layer: "b" }, { at: "end" }))).toBe("a c/F d e/G b");
    expect(show(drop(l, { layer: "e" }, { at: "into", folder: "G" }))).toBe(show(l));
  });

  it("drops a folder beside things, never inside another folder", () => {
    expect(show(drop(l, { folder: "F" }, { at: "after", layer: "e" }))).toBe("a d e/G b/F c/F");
    expect(show(drop(l, { folder: "G" }, { at: "into", folder: "F" }))).toBe("a e/G b/F c/F d");
    expect(show(drop(l, { folder: "F" }, { at: "end" }))).toBe("a d e/G b/F c/F");
    expect(show(drop(l, { folder: "F" }, { at: "before", layer: "b" }))).toBe(show(l));
  });

  it("makes a new folder with a free name, and never splits the old one", () => {
    expect(freeFolderName(list("a/Folder b"))).toBe("Folder 2");
    expect(show(intoNewFolder(l, "d", "New"))).toBe("a b/F c/F d/New e/G");
    expect(show(intoNewFolder(list("a/F b/F c/F"), "b", "New"))).toBe("b/New a/F c/F");
  });
});

describe("places in the preview", () => {
  const canvas = { width: 1920, height: 1080 };
  const size = { id: "x", width: 1000, height: 500 };
  const fit: Transform = { fit: true, x: 0, y: 0, scaleX: 1, scaleY: 1, rotation: 0, cropLeft: 0, cropTop: 0, cropRight: 0, cropBottom: 0 };
  const free: Transform = { ...fit, fit: false, x: 100, y: 200, scaleX: 0.5, scaleY: 0.5 };

  it("knows where a fitted, a cropped and a free layer are", () => {
    expect(boxOf(fit, size, canvas)).toEqual({ x: 0, y: 60, width: 1920, height: 960 });
    expect(boxOf(free, size, canvas)).toEqual({ x: 100, y: 200, width: 500, height: 250 });
    expect(boxOf({ ...free, cropLeft: 200, cropBottom: 100 }, size, canvas)).toEqual({ x: 100, y: 200, width: 400, height: 200 });
    expect(boxOf(unfit(fit, size, canvas), size, canvas)).toEqual(boxOf(fit, size, canvas));
  });

  it("finds turned and mirrored layers under the mouse", () => {
    const turned = { ...free, rotation: 90 };
    expect(contains(turned, size, canvas, { x: 0, y: 400 })).toBe(true);
    expect(contains(turned, size, canvas, { x: 300, y: 300 })).toBe(false);
    const mirrored = { ...free, scaleX: -0.5 };
    expect(contains(mirrored, size, canvas, { x: 0, y: 300 })).toBe(true);
    expect(contains(mirrored, size, canvas, { x: 300, y: 300 })).toBe(false);
    expect([isUpright(free), isUpright(turned), isUpright(mirrored)]).toEqual([true, false, false]);
  });

  it("moves, and lines up with the canvas when close", () => {
    expect(moved(free, size, canvas, 30, -50, 0).transform).toMatchObject({ x: 130, y: 150, scaleX: 0.5 });
    const near = moved(free, size, canvas, -96, 0, 10);
    expect(near.transform.x).toBe(0);
    expect(near.guides.x).toEqual([0]);
  });

  it("resizes from a corner in shape, from an edge without, and keeps the other side in place", () => {
    const corner = resized(free, size, canvas, "se", 250, 0, 0, false).transform;
    expect(corner).toMatchObject({ x: 100, y: 200, scaleX: 0.75, scaleY: 0.75 });
    const opposite = resized(free, size, canvas, "nw", 250, 0, 0, false).transform;
    expect(opposite).toMatchObject({ x: 350, y: 325, scaleX: 0.25, scaleY: 0.25 });
    expect(resized(free, size, canvas, "se", 250, 0, 0, true).transform).toMatchObject({ scaleX: 0.75, scaleY: 0.5 });
    expect(resized(free, size, canvas, "e", 250, 40, 0, false).transform).toMatchObject({ scaleX: 0.75, scaleY: 0.5 });
    expect(resized(fit, size, canvas, "se", -960, 0, 0, false).transform).toMatchObject({ fit: false, x: 0, y: 60, scaleX: 0.96, scaleY: 0.96 });
  });
});

async function openStudio() {
  const r = renderApp({ engineReady: true });
  await screen.findByRole("heading", { name: "Overview", level: 1 });
  await r.user.click(within(screen.getByRole("navigation", { name: "Main" })).getByRole("button", { name: /Studio/ }));
  await screen.findByRole("list", { name: "Layers" });
  return { ...r, items: () => r.db.collections[0].scenes[0].items };
}
const layers = () => within(screen.getByRole("list", { name: "Layers" }));

describe("files", () => {
  it("names a layer after its file", () => {
    expect(fileTitle("C:\\Users\\you\\My logo.v2.png")).toBe("My logo.v2");
    expect(fileTitle("/home/you/intro.mp4")).toBe("intro");
  });

  it("chooses an image with the button, and another one later", async () => {
    const { user, db, items } = await openStudio();
    await user.click(screen.getByRole("button", { name: "Add source" }));
    const dialog = within(screen.getByRole("dialog", { name: "Add source" }));
    await user.selectOptions(dialog.getByLabelText("Type"), "image");
    await user.click(dialog.getByRole("button", { name: "Add" }));
    expect(await dialog.findByRole("alert")).toHaveTextContent("Choose an image first.");
    db.overlays.nextPick = "/pictures/logo.png";
    await user.click(dialog.getByRole("button", { name: "Choose image file" }));
    await waitFor(() => expect(dialog.getByLabelText("Image file")).toHaveValue("/pictures/logo.png"));
    await user.click(dialog.getByRole("button", { name: "Add" }));
    await waitFor(() => expect(items().at(-1)).toMatchObject({ name: "logo", source: { kind: "image", path: "/pictures/logo.png" } }));
    db.overlays.nextPick = "/pictures/other.png";
    await user.click(await screen.findByRole("button", { name: "Choose image file" }));
    await waitFor(() => expect(items().at(-1)?.source).toEqual({ kind: "image", path: "/pictures/other.png" }));
  });

  it("changes nothing when choosing is cancelled", async () => {
    const { user, db } = await openStudio();
    await user.click(screen.getByRole("button", { name: "Add source" }));
    const dialog = within(screen.getByRole("dialog", { name: "Add source" }));
    await user.selectOptions(dialog.getByLabelText("Type"), "mediaFile");
    db.overlays.nextPick = null;
    await user.click(dialog.getByRole("button", { name: "Choose media file" }));
    expect(dialog.getByLabelText("Media file")).toHaveValue("");
  });
});

describe("layer list", () => {
  it("puts a layer in a folder, renames the folder, hides and locks it, and removes only the folder", async () => {
    const { user, items } = await openStudio();
    await user.click(layers().getByText("Microphone"));
    await user.click(screen.getByRole("button", { name: "Put in a new folder" }));
    expect(await layers().findByLabelText("Folder Folder")).toBeInTheDocument();
    await user.dblClick(layers().getByText("Folder"));
    await user.type(screen.getByLabelText("New name for folder Folder"), "{Control>}a{/Control}Sound{Enter}");
    await waitFor(() => expect(items()[1].folder).toBe("Sound"));
    await user.click(screen.getByRole("button", { name: "Hide folder Sound" }));
    await waitFor(() => expect(items()[1].visible).toBe(false));
    await user.click(screen.getByRole("button", { name: "Lock folder Sound" }));
    await waitFor(() => expect(items()[1].locked).toBe(true));
    await user.click(screen.getByRole("button", { name: "Close folder Sound" }));
    expect(layers().queryByText("Microphone")).toBeNull();
    await user.click(screen.getByRole("button", { name: "Remove folder, keep its layers" }));
    await waitFor(() => expect(items().map((i) => [i.id, i.folder])).toEqual([["i1", null], ["i2", null]]));
  });

  it("renames a layer in the list; Escape leaves it as it was", async () => {
    const { user, items } = await openStudio();
    await user.dblClick(layers().getByText("Display capture"));
    await user.keyboard("Nope{Escape}");
    expect(items()[0].name).toBe("Display capture");
    await user.dblClick(layers().getByText("Display capture"));
    await user.keyboard("Game{Enter}");
    await waitFor(() => expect(items()[0].name).toBe("Game"));
  });
});

describe("preview", () => {
  it("chooses, moves and nudges a layer, and leaves a locked one alone", async () => {
    const { user, items } = await openStudio();
    const stage = await screen.findByRole("application", { name: "Move layers" });
    // jsdom has no sizes: one screen pixel is one canvas pixel here.
    fireEvent.pointerDown(stage, { button: 0, clientX: 500, clientY: 500 });
    fireEvent.pointerMove(window, { clientX: 700, clientY: 540, altKey: true });
    fireEvent.pointerUp(window);
    await waitFor(() => expect(items()[0].transform).toMatchObject({ fit: false, x: 200, y: 100, scaleX: 1.92 }));
    expect(screen.getByTestId("layer-frame")).toBeInTheDocument();
    fireEvent.keyDown(stage, { key: "ArrowRight", shiftKey: true });
    await waitFor(() => expect(items()[0].transform.x).toBe(210));

    await user.click(screen.getByRole("button", { name: "Lock Display capture" }));
    await waitFor(() => expect(items()[0].locked).toBe(true));
    fireEvent.pointerDown(stage, { button: 0, clientX: 500, clientY: 500 });
    fireEvent.pointerMove(window, { clientX: 900, clientY: 900 });
    fireEvent.pointerUp(window);
    expect(items()[0].transform.x).toBe(210);
  });
});
