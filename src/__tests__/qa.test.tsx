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

describe("sound in a new scene", () => {
  it("is missing, says so, and is one click away; twice the same is pointed out", async () => {
    const { user, db } = renderApp({ engineReady: true });
    await user.click(await screen.findByRole("button", { name: "Studio" }));
    await user.click(await screen.findByRole("button", { name: "Add scene" }));
    expect(await screen.findByText(/viewers would hear nothing/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Add microphone" }));
    const items = () => db.collections[0].scenes.at(-1)!.items;
    await waitFor(() => expect(items().map((i) => i.name)).toEqual(["Microphone"]));
    await user.click(screen.getByRole("button", { name: "Add source" }));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Microphone" }));
    await user.click(await within(screen.getByRole("dialog")).findByRole("button", { name: "Add" }));
    await waitFor(() => expect(items().map((i) => i.name)).toEqual(["Microphone", "Microphone 2"]));
    expect(screen.getByText(/twice as loud/)).toBeInTheDocument();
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
