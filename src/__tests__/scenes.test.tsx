import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { renderApp } from "../test/render";

async function openStudio(pro = false) {
  const r = renderApp({ engineReady: true });
  await screen.findByRole("heading", { name: "Overview", level: 1 });
  if (pro) await r.user.click(within(screen.getAllByRole("radiogroup", { name: "Interface mode" })[0]).getByRole("radio", { name: "Pro" }));
  await r.user.click(within(screen.getByRole("navigation", { name: "Main" })).getByRole("button", { name: /Studio/ }));
  await screen.findByRole("list", { name: "Scenes" });
  return r;
}

const scenes = () => within(screen.getByRole("list", { name: "Scenes" }));
const sources = () => within(screen.getByRole("list", { name: "Layers" }));

describe("scene editor", () => {
  it("shows the active scene's sources, top layer first", async () => {
    await openStudio();
    expect(scenes().getByText("Scene 1").closest("[aria-current]")).not.toBeNull();
    const names = sources().getAllByRole("listitem").map((li) => li.textContent);
    expect(names).toEqual(["Microphone", "Display capture"]);
  });

  it("adds, renames, switches and deletes scenes", async () => {
    const { user, db } = await openStudio();
    await user.click(screen.getByRole("button", { name: "Add scene" }));
    await user.click(await scenes().findByText("Scene 2"));
    await waitFor(() => expect(db.settings.activeSceneId).not.toBe("s1"));
    expect(screen.getByRole("button", { name: "Add the first source" })).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Rename scene" }));
    const input = screen.getByLabelText("Name", { selector: "#nd-name" });
    await user.clear(input);
    await user.type(input, "scene 1{Enter}");
    expect(await screen.findByText(/already exists/)).toBeInTheDocument();
    await user.clear(input);
    await user.type(input, "Just Chatting{Enter}");
    expect(await scenes().findByText("Just Chatting")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Delete scene" }));
    await user.click(within(screen.getByRole("dialog", { name: "Remove “Just Chatting”?" })).getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(db.collections[0].scenes).toHaveLength(1));
    expect(screen.getByRole("button", { name: "Delete scene" })).toBeDisabled();
  });

  it("adds a source with a real device and selects it", async () => {
    const { user, db } = await openStudio();
    await user.click(screen.getByRole("button", { name: "Add source" }));
    const dialog = screen.getByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: "Display capture" }));
    await within(dialog).findByRole("option", { name: "Display 1 (1920×1080)" });
    await user.selectOptions(within(dialog).getByLabelText("Device"), "0");
    await user.type(within(dialog).getByLabelText("Name (optional)"), "Game screen");
    await user.click(within(dialog).getByRole("button", { name: "Add" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(sources().getAllByRole("listitem")[0]).toHaveTextContent("Game screen");
    expect(db.collections[0].scenes[0].items.at(-1)?.source).toEqual({ kind: "display", deviceId: "0" });
    expect(screen.getByLabelText("Name", { selector: "#pp-name" })).toHaveValue("Game screen");
  });

  it("rejects a relative image path with the backend's message", async () => {
    const { user, db } = await openStudio();
    await user.click(screen.getByRole("button", { name: "Add source" }));
    const dialog = screen.getByRole("dialog");
    db.overlays.nextPick = "logo.png";
    await user.click(within(dialog).getByRole("button", { name: "Image" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(/absolute/);
  });

  it("toggles visibility, locks, reorders and removes sources", async () => {
    const { user, db } = await openStudio();
    await user.click(screen.getByRole("button", { name: "Hide Display capture" }));
    await waitFor(() => expect(db.collections[0].scenes[0].items[0].visible).toBe(false));
    await user.click(sources().getByText("Display capture"));
    await user.click(screen.getByRole("button", { name: "Move source up" }));
    await waitFor(() => expect(db.collections[0].scenes[0].items.map((i) => i.id)).toEqual(["i2", "i1"]));
    await user.click(screen.getByRole("button", { name: "Remove source" }));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Cancel" }));
    expect(db.collections[0].scenes[0].items).toHaveLength(2);
    await user.click(screen.getByRole("button", { name: "Remove source" }));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(db.collections[0].scenes[0].items).toHaveLength(1));
  });

  it("edits a transform in Pro mode and refuses changes while locked", async () => {
    const { user, db } = await openStudio(true);
    await user.click(sources().getByText("Display capture"));
    await user.click(screen.getByRole("switch", { name: "Fit to canvas" }));
    await waitFor(() => expect(db.collections[0].scenes[0].items[0].transform.fit).toBe(false));
    const x = await screen.findByLabelText("X (px)");
    await user.clear(x);
    await user.type(x, "960");
    await user.click(screen.getByRole("button", { name: "Apply transform" }));
    await waitFor(() => expect(db.collections[0].scenes[0].items[0].transform.x).toBe(960));

    await user.click(screen.getByRole("button", { name: "Lock Display capture" }));
    await waitFor(() => expect(db.collections[0].scenes[0].items[0].locked).toBe(true));
    expect(screen.getByRole("switch", { name: "Fit to canvas" })).toBeDisabled();
  });
});

describe("folders and collection files", () => {
  it("groups scenes under a folder set in the scene dialog", async () => {
    const { user, db } = await openStudio();
    await user.click(screen.getByRole("button", { name: "Rename scene" }));
    await user.type(screen.getByLabelText("Folder (optional)"), "Intermission{Enter}");
    await waitFor(() => expect(db.collections[0].scenes[0].folder).toBe("Intermission"));
    expect(scenes().getByLabelText("Folder Intermission")).toBeInTheDocument();
  });

  it("exports and imports scene collections in Pro mode", async () => {
    const { user, db } = await openStudio(true);
    await user.click(screen.getByRole("button", { name: "Export scene collection" }));
    expect(await screen.findByText("Exported “Default”.")).toBeInTheDocument();
    expect(db.exported).toContain("Scene 1");
    await user.click(screen.getByRole("button", { name: "Import scene collection" }));
    expect(await screen.findByText("Imported “Imported”.")).toBeInTheDocument();
    expect(scenes().getByText("Live")).toBeInTheDocument();
    expect(scenes().getByLabelText("Folder Show")).toBeInTheDocument();
  });
});
