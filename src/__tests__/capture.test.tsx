import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { windowLabel } from "../features/studio/sourceKinds";
import type { MemoryBackendOptions } from "../test/memoryBackend";
import { renderApp } from "../test/render";

const nav = () => within(screen.getByRole("navigation", { name: "Main" }));
const WINDOWS_PC: MemoryBackendOptions = { engineReady: true, capabilities: { gameCapture: true, applicationAudioCapture: true } };

async function addSource(opts: MemoryBackendOptions = WINDOWS_PC) {
  const r = renderApp(opts);
  await screen.findByRole("heading", { name: "Overview", level: 1 });
  await r.user.click(nav().getByRole("button", { name: /Studio/ }));
  await r.user.click(await screen.findByRole("button", { name: "Add source" }));
  const dialog = within(await screen.findByRole("dialog"));
  return { ...r, dialog };
}

const lastItem = (db: ReturnType<typeof renderApp>["db"]) => db.collections[0].scenes[0].items.at(-1)!;

describe("window ids", () => {
  it("turns saved window ids into readable names", () => {
    expect(windowLabel("Minecraft 1.21:GLFW30:javaw.exe", null)).toBe("Minecraft 1.21 (javaw.exe)");
    expect(windowLabel("Time#3A 12#3A00:Cls:clock.exe", null)).toBe("Time: 12:00 (clock.exe)");
    expect(windowLabel("12582920\r\nRogueCaptureTest\r\nffplay", null)).toBe("RogueCaptureTest");
    expect(windowLabel("x:y:z.exe", [{ id: "x:y:z.exe", name: "[z.exe]: x", kind: "window", isDefault: false }])).toBe("[z.exe]: x");
  });
});

describe("capture sources", () => {
  it("marks game capture and application audio as Windows-only elsewhere", async () => {
    const { dialog } = await addSource({ engineReady: true });
    expect(dialog.getByRole("button", { name: "Game capture (Windows only)" })).toBeDisabled();
    expect(dialog.getByRole("button", { name: "Application audio (Windows 10 or later)" })).toBeDisabled();
    expect(dialog.getByRole("button", { name: "Window capture" })).toBeEnabled();
  });

  it("adds game capture for any fullscreen game", async () => {
    const { user, dialog, db } = await addSource();
    await user.click(dialog.getByRole("button", { name: "Game capture" }));
    expect(dialog.getByRole("radio", { name: "Any fullscreen game" })).toHaveAttribute("aria-checked", "true");
    await user.click(dialog.getByRole("button", { name: "Add" }));
    await waitFor(() => expect(lastItem(db).source).toEqual({ kind: "gameCapture", window: null, captureCursor: false }));
    expect(lastItem(db).name).toBe("Game capture");
  });

  it("adds game capture for one game, named after it", async () => {
    const { user, dialog, db } = await addSource();
    await user.click(dialog.getByRole("button", { name: "Game capture" }));
    await user.click(dialog.getByRole("radio", { name: "A specific game" }));
    await user.click(dialog.getByRole("button", { name: "Add" }));
    expect(await dialog.findByRole("alert")).toHaveTextContent("Choose a window.");
    await user.selectOptions(await dialog.findByLabelText("Game"), "Minecraft 1.21:GLFW30:javaw.exe");
    await user.click(dialog.getByLabelText("Capture the mouse cursor"));
    await user.click(dialog.getByRole("button", { name: "Add" }));
    await waitFor(() => expect(lastItem(db).source).toEqual({ kind: "gameCapture", window: "Minecraft 1.21:GLFW30:javaw.exe", captureCursor: true }));
    expect(lastItem(db).name).toBe("[javaw.exe]: Minecraft 1.21");
    // Properties: switch back to any fullscreen game.
    await user.click(await screen.findByRole("radio", { name: "Any fullscreen game" }));
    await waitFor(() => expect(lastItem(db).source).toEqual({ kind: "gameCapture", window: null, captureCursor: true }));
    // The list of games is only there for a specific one, and choosing that way works here too.
    expect(screen.queryByLabelText("Game")).toBeNull();
    await user.click(screen.getByRole("radio", { name: "A specific game" }));
    await user.selectOptions(await screen.findByLabelText("Game"), "Minecraft 1.21:GLFW30:javaw.exe");
    await waitFor(() => expect(lastItem(db).source).toMatchObject({ window: "Minecraft 1.21:GLFW30:javaw.exe" }));
  });

  it("adds window capture with the cursor on by default, and refreshes the list", async () => {
    const { user, dialog, db } = await addSource();
    await user.click(dialog.getByRole("button", { name: "Window capture" }));
    expect(dialog.getByLabelText("Capture the mouse cursor")).toBeChecked();
    db.windows.push({ id: "OBS-free:Qt:stream.exe", name: "[stream.exe]: Notes", kind: "window", isDefault: false });
    await user.click(dialog.getByRole("button", { name: "Refresh window list" }));
    await user.selectOptions(await dialog.findByLabelText("Window"), "OBS-free:Qt:stream.exe");
    await user.click(dialog.getByRole("button", { name: "Add" }));
    await waitFor(() => expect(lastItem(db).source).toEqual({ kind: "windowCapture", window: "OBS-free:Qt:stream.exe", captureCursor: true }));
  });

  it("explains when no windows are open", async () => {
    const r = renderApp(WINDOWS_PC);
    r.db.windows = [];
    await screen.findByRole("heading", { name: "Overview", level: 1 });
    await r.user.click(nav().getByRole("button", { name: /Studio/ }));
    await r.user.click(await screen.findByRole("button", { name: "Add source" }));
    const dialog = within(await screen.findByRole("dialog"));
    await r.user.click(dialog.getByRole("button", { name: "Window capture" }));
    expect(await dialog.findByText(/No windows found/)).toBeInTheDocument();
  });

  it("adds one application's audio and shows it in the mixer", async () => {
    const { user, dialog, db } = await addSource();
    await user.click(dialog.getByRole("button", { name: "Application audio" }));
    await user.selectOptions(await dialog.findByLabelText("Application"), "Spotify Premium:Chrome_WidgetWin_0:Spotify.exe");
    await user.click(dialog.getByRole("button", { name: "Add" }));
    await waitFor(() => expect(lastItem(db).source).toEqual({ kind: "applicationAudio", window: "Spotify Premium:Chrome_WidgetWin_0:Spotify.exe" }));
    expect(lastItem(db).name).toBe("[Spotify.exe]: Spotify Premium audio");
    await user.click(nav().getByRole("button", { name: /Audio/ }));
    expect(await screen.findByText("[Spotify.exe]: Spotify Premium audio")).toBeInTheDocument();
  });
});
