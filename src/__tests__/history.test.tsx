import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { copyName, NO_HISTORY, record, travel } from "../features/studio/history";
import type { SceneItem } from "../lib/types";
import { renderApp } from "../test/render";

const item = (id: string, x = 0, name = id) => ({ id, name, visible: true, locked: false, folder: null, transform: { x } }) as unknown as SceneItem;

describe("steps", () => {
  it("goes back and forward, and a new change drops what was undone", () => {
    const [a, b, c] = [[item("a")], [item("a"), item("b")], [item("a", 5)]];
    let h = record(NO_HISTORY, a, b, 0);
    const back = travel(h, b, "undo")!;
    expect(back.items).toBe(a);
    expect(travel(back.history, a, "redo")!.items).toBe(b);
    h = record(back.history, a, c, 0);
    expect(h.redo).toEqual([]);
    expect(h.undo).toHaveLength(1);
  });

  it("makes one step of a drag, however long it takes, and of quick changes to one thing", () => {
    let h = record(NO_HISTORY, [item("a", 0)], [item("a", 1)], 0, { open: true });
    h = record(h, [item("a", 1)], [item("a", 2)], 5000, { open: true });
    h = record(h, [item("a", 2)], [item("a", 3)], 9000);
    expect(h.undo).toHaveLength(1);
    // The next drag is its own step, even at once.
    h = record(h, [item("a", 3)], [item("a", 4)], 9001, { open: true });
    expect(h.undo).toHaveLength(2);
    // A drag that ends where it already was is over, too.
    h = record(h, [item("a", 4)], [item("a", 4)], 9002);
    h = record(h, [item("a", 4)], [item("a", 5)], 9003);
    expect(h.undo).toHaveLength(3);
    h = record(h, [item("a", 5)], [item("a", 6)], 9100);
    expect(h.undo).toHaveLength(3);
    h = record(h, [item("a", 6)], [item("a", 6, "New")], 9200);
    expect(h.undo).toHaveLength(4);
    expect(travel(h, [item("a", 6, "New")], "undo")!.items).toEqual([item("a", 6)]);
  });

  it("doesn't throw away what something else changed", () => {
    const h = record(NO_HISTORY, [item("a")], [item("a", 1)], 0);
    expect(travel(h, [item("a", 1, "Renamed by automation")], "undo")).toBeNull();
  });

  it("finds a free name for a copy", () => {
    expect(copyName("Logo", [])).toBe("Logo");
    expect(copyName("Logo", ["Logo"])).toBe("Logo copy");
    expect(copyName("Logo copy", ["Logo", "Logo copy"])).toBe("Logo copy 2");
    expect(copyName("x".repeat(64), ["x".repeat(64)]).length).toBeLessThanOrEqual(64);
  });
});

async function openStudio() {
  const { user, db } = renderApp({ engineReady: true });
  await user.click(await screen.findByRole("button", { name: "Studio" }));
  await screen.findByRole("list", { name: "Layers" });
  return { user, db, items: () => db.collections[0].scenes[0].items };
}
const layers = () => within(screen.getByRole("list", { name: "Layers" }));

describe("keys in Studio", () => {
  it("removes with Delete, and undoes and redoes", async () => {
    const { user, items } = await openStudio();
    expect(screen.getByRole("button", { name: "Undo" })).toBeDisabled();
    await user.click(layers().getByText("Microphone"));
    await user.keyboard("{Delete}");
    await waitFor(() => expect(items().map((i) => i.id)).toEqual(["i1"]));
    await user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(items().map((i) => i.id)).toEqual(["i1", "i2"]));
    await user.keyboard("{Control>}{Shift>}z{/Shift}{/Control}");
    await waitFor(() => expect(items()).toHaveLength(1));
    await user.click(screen.getByRole("button", { name: "Undo" }));
    await waitFor(() => expect(items()).toHaveLength(2));
    await user.click(screen.getByRole("button", { name: "Redo" }));
    await waitFor(() => expect(items()).toHaveLength(1));
  });

  it("copies to another scene, and leaves keys in a text box alone", async () => {
    const { user, db, items } = await openStudio();
    await user.click(layers().getByText("Display capture"));
    await user.keyboard("{Control>}c{/Control}{Control>}v{/Control}");
    await waitFor(() => expect(items().map((i) => i.name)).toContain("Display capture copy"));
    await user.click(screen.getByRole("button", { name: "Add scene" }));
    await waitFor(() => expect(db.collections[0].scenes.length).toBeGreaterThan(1));
    await screen.findByText(/This scene is empty/);
    await user.keyboard("{Control>}v{/Control}");
    await waitFor(() => expect(db.collections[0].scenes.at(-1)!.items.map((i) => i.name)).toEqual(["Display capture"]));

    await user.click(layers().getByText("Display capture"));
    const name = screen.getByLabelText("Name");
    await user.click(name);
    await user.keyboard("{Backspace}{Delete}{Control>}d{/Control}");
    expect(name).toHaveValue("Display captur");
    expect(db.collections[0].scenes.at(-1)!.items).toHaveLength(1);
  });

  it("does nothing behind a window that's open", async () => {
    const { user, items } = await openStudio();
    await user.click(layers().getByText("Microphone"));
    await user.click(screen.getByRole("button", { name: "Add source" }));
    fireEvent.keyDown(document.body, { key: "Delete" });
    await new Promise((r) => setTimeout(r, 30));
    expect(items()).toHaveLength(2);
  });
});

describe("pictures", () => {
  it("adds a small one at its own size, as one step", async () => {
    const { user, db, items } = await openStudio();
    db.overlays.nextPick = "/home/me/logo.png";
    await user.click(screen.getByRole("button", { name: "Add source" }));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Image" }));
    await waitFor(() => expect(items().at(-1)!.transform).toMatchObject({ fit: false, scaleX: 1, x: 460, y: 290 }));
    await user.click(screen.getByRole("button", { name: "Undo" }));
    await waitFor(() => expect(items()).toHaveLength(2));
  });

  it("says when the file is gone", async () => {
    const { user, db } = await openStudio();
    db.missing = ["i1"];
    expect(await layers().findByRole("img", { name: "The file is gone" }, { timeout: 4000 })).toBeInTheDocument();
    await user.click(layers().getByText("Display capture"));
    expect(screen.getByText("The file is gone")).toBeInTheDocument();
  });
});

describe("video settings while recording", () => {
  it("says that they're used afterwards", async () => {
    const { user } = await openStudio();
    await user.click(screen.getByRole("button", { name: "Record" }));
    await screen.findByRole("button", { name: "Stop recording" });
    await user.click(screen.getByRole("button", { name: "Active output format" }));
    await user.selectOptions(await screen.findByLabelText("Frame rate"), "60");
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    expect(await screen.findByText(/Used once you stop streaming and recording/)).toBeInTheDocument();
  });
});

describe("Overview", () => {
  it("shows what's really there, and brings you to what's next", async () => {
    const { user } = renderApp({ engineReady: true });
    expect(await screen.findByText(/“Scene 1” has 2 sources/)).toBeInTheDocument();
    expect(screen.queryByText(/milestone/i)).toBeNull();
    await user.click(screen.getByRole("button", { name: "Add a destination" }));
    expect(await screen.findByRole("heading", { name: "Destinations", level: 1 })).toBeInTheDocument();
  });
});

describe("a new scene", () => {
  it("opens at once, but not while recording", async () => {
    const { user, db } = await openStudio();
    await user.click(screen.getByRole("button", { name: "Add scene" }));
    await waitFor(() => expect(db.settings.activeSceneId).toBe(db.collections[0].scenes[1].id));
    await user.click(screen.getByRole("button", { name: "Record" }));
    await screen.findByRole("button", { name: "Stop recording" });
    await user.click(screen.getByRole("button", { name: "Add scene" }));
    expect(await screen.findByText(/Viewers see it as soon as you open it/)).toBeInTheDocument();
    expect(db.settings.activeSceneId).toBe(db.collections[0].scenes[1].id);
  });
});
