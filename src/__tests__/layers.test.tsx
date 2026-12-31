import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { fileTitle } from "../features/studio/FileField";
import { boxOf, centred, contains, isUpright, moved, originalSize, resized, unfit } from "../features/studio/geometry";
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

  it("puts a layer in the middle, also a turned one, and at its own size", () => {
    expect(centred(free, size, canvas)).toMatchObject({ x: 710, y: 415, scaleX: 0.5 });
    expect(originalSize(fit, size, canvas)).toMatchObject({ fit: false, x: 460, y: 290, scaleX: 1, scaleY: 1 });
    const turned = centred({ ...free, rotation: 90 }, size, canvas);
    expect([turned.x, turned.y].map(Math.round)).toEqual([1085, 290]);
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

  it("adds the chosen images at once, and swaps one for another later", async () => {
    const { user, db, items } = await openStudio();
    await user.click(screen.getByRole("button", { name: "Add source" }));
    db.overlays.nextPick = "/pictures/frame.png|/pictures/logo.png";
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Image" }));
    await waitFor(() => expect(items().map((i) => i.name)).toEqual(["Display capture", "Microphone", "frame", "logo"]));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(items().at(-1)?.source).toEqual({ kind: "image", path: "/pictures/logo.png" });
    db.overlays.nextPick = "/pictures/other.png";
    await user.click(await screen.findByRole("button", { name: "Choose image file" }));
    await waitFor(() => expect(items().at(-1)?.source).toEqual({ kind: "image", path: "/pictures/other.png" }));
  });

  it("changes nothing when choosing is cancelled", async () => {
    const { user, db, items } = await openStudio();
    await user.click(screen.getByRole("button", { name: "Add source" }));
    db.overlays.nextPick = null;
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Video or sound" }));
    expect(screen.getByRole("dialog", { name: "What do you want to add?" })).toBeInTheDocument();
    expect(items()).toHaveLength(2);
  });

  it("takes files dropped on the window, and says which ones it can't use", async () => {
    const { db, items } = await openStudio();
    await waitFor(() => expect(db.fileDrop).not.toBeNull());
    act(() => db.fileDrop!({ type: "over" }));
    expect(screen.getByText("Drop images, videos or sounds here")).toBeInTheDocument();
    act(() => db.fileDrop!({ type: "drop", paths: ["/a/Intro.MP4", "/a/letter.docx", "/a/cat.gif"] }));
    await waitFor(() => expect(items()).toHaveLength(4));
    expect(items().slice(2).map((i) => [i.name, i.source.kind])).toEqual([["Intro", "mediaFile"], ["cat", "image"]]);
    expect(await screen.findByRole("alert")).toHaveTextContent("letter.docx");
    expect(screen.queryByText("Drop images, videos or sounds here")).toBeNull();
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
    await user.click(screen.getByRole("button", { name: "Remove folder, keep its sources" }));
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

describe("right mouse button", () => {
  const menu = () => within(screen.getByRole("menu"));

  it("hides, sizes, duplicates, reorders and removes a source", async () => {
    const { user, items } = await openStudio();
    const open = async (name: string) => user.pointer({ keys: "[MouseRight]", target: layers().getByText(name) });
    await waitFor(() => expect(screen.getByRole("application", { name: "Move layers" })).toBeInTheDocument());
    await open("Display capture");
    await user.click(menu().getByRole("menuitem", { name: "Original size" }));
    await waitFor(() => expect(items()[0].transform).toMatchObject({ fit: false, scaleX: 1, x: 460, y: 290 }));
    expect(screen.queryByRole("menu")).toBeNull();
    await open("Display capture");
    await user.click(menu().getByRole("menuitem", { name: "Duplicate" }));
    await waitFor(() => expect(items().at(-1)).toMatchObject({ name: "Display capture copy", transform: { x: 460 } }));
    await open("Display capture copy");
    await user.click(menu().getByRole("menuitem", { name: "Send to the back" }));
    await waitFor(() => expect(items()[0].name).toBe("Display capture copy"));
    await open("Display capture copy");
    await user.click(menu().getByRole("menuitem", { name: "Hide" }));
    await waitFor(() => expect(items()[0].visible).toBe(false));
    await open("Display capture copy");
    await user.click(menu().getByRole("menuitem", { name: "Remove…" }));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(items()).toHaveLength(2));
  });

  it("renames from the menu; Escape closes the menu", async () => {
    const { user, items } = await openStudio();
    await user.pointer({ keys: "[MouseRight]", target: layers().getByText("Microphone") });
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("menu")).toBeNull();
    await user.pointer({ keys: "[MouseRight]", target: layers().getByText("Microphone") });
    await user.click(menu().getByRole("menuitem", { name: "Rename" }));
    await user.type(screen.getByLabelText("New name for Microphone"), "{Control>}a{/Control}Voice{Enter}");
    await waitFor(() => expect(items()[1].name).toBe("Voice"));
  });
});

describe("the boxes under the preview", () => {
  it("mutes from the mixer, and records and streams from the controls", async () => {
    const { user, items } = await openStudio();
    await user.click(within(screen.getByRole("region", { name: "Audio mixer" })).getByRole("button", { name: "Mute Microphone" }));
    await waitFor(() => expect(items()[1].audio.muted).toBe(true));
    const controls = within(screen.getByRole("region", { name: "Controls" }));
    await user.click(controls.getByRole("button", { name: "Start recording" }));
    expect(await controls.findByRole("button", { name: "Finish recording" })).toBeInTheDocument();
    // The top bar knows too.
    expect(screen.getByRole("button", { name: "Stop recording" })).toBeInTheDocument();
    await user.click(controls.getByRole("button", { name: "Finish recording" }));
    await user.click(await controls.findByRole("button", { name: "Set up streaming" }));
    expect(await screen.findByRole("heading", { name: "Destinations", level: 1 })).toBeInTheDocument();
  });
});
