// Problems found by using the program as a new user would.
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";
import { TextInput } from "../components/ui";
import { renderApp } from "../test/render";

const nav = () => within(screen.getByRole("navigation", { name: "Main" }));

function Box() {
  const [n, setN] = useState(4500);
  return (
    <>
      <TextInput aria-label="Bitrate" type="number" value={n} onChange={(e) => setN(Number(e.target.value))} />
      <output>{n}</output>
    </>
  );
}

describe("number boxes", () => {
  it("can be emptied and typed in again", async () => {
    const user = userEvent.setup();
    render(<Box />);
    const box = screen.getByLabelText<HTMLInputElement>("Bitrate");
    await user.clear(box);
    expect(box.value).toBe("");
    await user.type(box, "2500");
    expect(box.value).toBe("2500");
    expect(screen.getByRole("status")).toHaveTextContent("2500");
    await user.clear(box);
    await user.tab();
    expect(box.value).toBe("0");
  });
});

describe("recordings", () => {
  const entry = (id: string, fileExists: boolean) => ({ id, kind: "recording", path: `/v/${id}.mp4`, container: "fragmentedMp4", width: 1920, height: 1080, fps: "60", startedAt: 1_000, endedAt: 61_000, bytes: 5_000_000, error: null, fileExists });

  it("can be played and shown in their folder, unless the file is gone", async () => {
    const { user, db } = renderApp({ engineReady: true });
    await screen.findByRole("heading", { name: "Overview", level: 1 });
    db.history = [entry("one", true), entry("gone", false)] as typeof db.history;
    await user.click(nav().getByRole("button", { name: "Recordings" }));
    await user.click(await screen.findByRole("button", { name: "Play one.mp4" }));
    await user.click(screen.getByRole("button", { name: "Show one.mp4 in its folder" }));
    expect(db.opened).toEqual(["play one", "folder one"]);
    expect(screen.queryByRole("button", { name: "Play gone.mp4" })).toBeNull();
    db.history[0].fileExists = false;
    await user.click(screen.getByRole("button", { name: "Play one.mp4" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("The file isn't there any more");
  });
});

describe("the mixer", () => {
  const studio = async () => {
    const r = renderApp({ engineReady: true });
    await r.user.click(await screen.findByRole("button", { name: "Studio" }));
    await screen.findByRole("region", { name: "Audio mixer" });
    return { ...r, dock: () => within(screen.getByRole("region", { name: "Audio mixer" })), names: () => r.db.mixer.map((c) => c.name) };
  };

  it("takes channels from a list, for every scene, without making them sources", async () => {
    const { user, db, dock, names } = await studio();
    db.outputs = ["Game (Wave Link)", "Music (Wave Link)", "Voice Chat (Wave Link)"];
    db.mixer = [];
    const sources = JSON.stringify(db.collections);
    await user.click(dock().getByRole("button", { name: "Add sound" }));
    const dlg = within(screen.getByRole("dialog"));
    expect(dlg.getByRole("button", { name: "Add" })).toBeDisabled();
    await user.click(await dlg.findByLabelText(/Game/));
    await user.click(dlg.getByLabelText(/Music/));
    await user.click(dlg.getByLabelText(/Voice Chat/));
    await user.click(dlg.getByLabelText(/Voice Chat/));
    await user.click(dlg.getByRole("button", { name: "Add 2 channels" }));
    await waitFor(() => expect(names()).toEqual(["Game (Wave Link)", "Music (Wave Link)"]));
    expect(JSON.stringify(db.collections)).toBe(sources);
    expect(within(screen.getByRole("list", { name: "Layers" })).queryByText(/Wave Link/)).toBeNull();

    // Also there in a new scene, and known as "in the mixer" next time.
    await user.click(screen.getByRole("button", { name: "Add scene" }));
    expect(await dock().findByRole("slider", { name: "Game (Wave Link) volume" })).toBeInTheDocument();
    await user.click(dock().getByRole("button", { name: "Add sound" }));
    expect(await within(screen.getByRole("dialog")).findByLabelText(/Game/)).toBeDisabled();
  });

  it("mutes, removes and puts back a channel with its volume", async () => {
    const { user, db, dock, names } = await studio();
    await user.click(screen.getByRole("button", { name: "Add scene" }));
    await user.click(await dock().findByRole("button", { name: "Add desktop audio" }));
    await user.click(await dock().findByRole("button", { name: "Mute Desktop audio" }));
    await waitFor(() => expect(db.mixer[0].audio.muted).toBe(true));
    await user.click(dock().getByRole("button", { name: "Remove Desktop audio from the mixer" }));
    await waitFor(() => expect(names()).toEqual([]));
    await user.click(await screen.findByRole("button", { name: "Put it back" }));
    await waitFor(() => expect(db.mixer.map((c) => c.audio.muted)).toEqual([true]));
  });

  it("opens the name, device and filters of a channel", async () => {
    const { user, db, dock } = await studio();
    await user.click(screen.getByRole("button", { name: "Add scene" }));
    await user.click(await dock().findByRole("button", { name: "Add microphone" }));
    await user.click(await dock().findByRole("button", { name: "Microphone" }));
    const panel = within(screen.getByRole("region", { name: "Properties" }));
    const name = panel.getByLabelText("Name");
    await user.clear(name);
    await user.type(name, "My voice{Enter}");
    await waitFor(() => expect(db.mixer[0].name).toBe("My voice"));
    expect(panel.queryByText("Fit to canvas")).toBeNull();
  });

  it("shows sound once when it's in the mixer and in the scene, and says so", async () => {
    const { user, dock, names } = await studio();
    await user.click(dock().getByRole("button", { name: "Add sound" }));
    await user.click(await within(screen.getByRole("dialog")).findByLabelText(/^Microphone/));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Add" }));
    await waitFor(() => expect(names()).toEqual(["Microphone"]));
    expect(dock().getAllByRole("slider")).toHaveLength(1);
    await user.click(screen.getByRole("button", { name: "Add source" }));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Microphone" }));
    await user.click(await within(screen.getByRole("dialog")).findByRole("button", { name: "Add" }));
    expect(await screen.findByText(/You hear it once/)).toBeInTheDocument();
  });

  it("is also on the Audio page", async () => {
    const { user, db } = renderApp({ engineReady: true });
    await screen.findByRole("heading", { name: "Overview", level: 1 });
    db.outputs = ["Music (Wave Link)"];
    await user.click(nav().getByRole("button", { name: "Audio" }));
    await user.click(await screen.findByRole("button", { name: "Add sound" }));
    await user.click(await within(screen.getByRole("dialog")).findByLabelText(/Music/));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Add" }));
    await user.click(await screen.findByRole("button", { name: "Remove Music (Wave Link) from the mixer" }));
    await waitFor(() => expect(db.mixer).toEqual([]));
  });
});

describe("overlay editor", () => {
  async function editor() {
    const r = renderApp({ engineReady: true });
    await r.user.click(await screen.findByRole("button", { name: "Overlays" }));
    await r.user.click((await screen.findAllByRole("button", { name: "New overlay" }))[0]);
    await r.user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Create" }));
    await screen.findByRole("button", { name: "Add widget" });
    return r;
  }

  it("undoes with the keyboard wherever you clicked last", async () => {
    const { user } = await editor();
    await user.click(screen.getByRole("button", { name: "Add widget" }));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: /^Text/ }));
    await user.click(screen.getByRole("button", { name: "Test alert" }));
    expect(screen.getByRole("button", { name: "Hide Text" })).toBeInTheDocument();
    await user.keyboard("{Control>}z{/Control}");
    expect(screen.queryByRole("button", { name: "Hide Text" })).toBeNull();
    // Once, not twice, with the canvas in focus.
    await user.keyboard("{Control>}{Shift>}z{/Shift}{/Control}");
    screen.getByRole("application", { name: "Overlay canvas" }).focus();
    await user.keyboard("{Delete}");
    expect(screen.queryByRole("button", { name: "Hide Text" })).toBeNull();
  });

  it("keeps a change made just before you leave the page", async () => {
    const { user, db } = await editor();
    fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Renamed" } });
    await user.click(nav().getByRole("button", { name: "Studio" }));
    await waitFor(() => expect(db.overlays.list[0].name).toBe("Renamed"));
  });
});
