import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { renderApp } from "../test/render";

const nav = () => within(screen.getByRole("navigation", { name: "Main" }));

async function open(section: RegExp, pro = false) {
  const r = renderApp({ engineReady: true });
  await screen.findByRole("heading", { name: "Overview", level: 1 });
  if (pro) await r.user.click(within(screen.getAllByRole("radiogroup", { name: "Interface mode" })[0]).getByRole("radio", { name: "Pro" }));
  await r.user.click(nav().getByRole("button", { name: section }));
  return r;
}

describe("recording", () => {
  it("records from the Recordings page and lists the file in history", async () => {
    const { user, db } = await open(/Recordings/);
    await user.click(await screen.findByRole("button", { name: "Start recording" }));
    expect(await screen.findByText("● REC")).toBeInTheDocument();
    expect(db.recording).not.toBeNull();
    await user.click(within(screen.getByRole("main")).getByRole("button", { name: "Stop recording" }));
    await waitFor(() => expect(db.recording).toBeNull());
    const history = within(await screen.findByRole("list", { name: "Recording history" }));
    expect(history.getByText("Rogue Studio 1.mp4")).toBeInTheDocument();
    await user.click(history.getByRole("button", { name: "Remove Rogue Studio 1.mp4 from history" }));
    await waitFor(() => expect(db.history).toHaveLength(0));
  });

  it("toggles recording from the top bar and shows elapsed time", async () => {
    const { user, db } = renderApp({ engineReady: true });
    await user.click(await screen.findByRole("button", { name: "Record" }));
    await waitFor(() => expect(db.recording).not.toBeNull());
    expect(await screen.findByRole("button", { name: "Stop recording" })).toHaveTextContent(/\d:\d\d/);
  });

  it("saves replays from the replay buffer", async () => {
    const { user, db } = await open(/Recordings/);
    await user.click(await screen.findByRole("button", { name: "Start replay buffer" }));
    await user.click(await screen.findByRole("button", { name: "Save replay" }));
    expect(await screen.findByText(/Saved Replay 1\.mkv/)).toBeInTheDocument();
    expect(db.replay?.saved).toHaveLength(1);
  });
});

describe("transitions and studio mode", () => {
  it("saves the chosen transition and duration", async () => {
    const { user, db } = await open(/Studio/);
    await user.selectOptions(await screen.findByLabelText("Transition"), "swipe");
    await waitFor(() => expect(db.settings.transition.kind).toBe("swipe"));
    const d = screen.getByLabelText("Transition duration");
    fireEvent.change(d, { target: { value: "800" } });
    fireEvent.blur(d);
    await waitFor(() => expect(db.settings.transition.durationMs).toBe(800));
  });

  it("prepares a scene off air and transitions it to program", async () => {
    const { user, db } = await open(/Studio/);
    await user.click(await screen.findByRole("button", { name: "Add scene" }));
    // A new scene opens at once; go back to the first.
    await waitFor(() => expect(db.settings.activeSceneId).not.toBe("s1"));
    await user.click(within(screen.getByRole("list", { name: "Scenes" })).getByText("Scene 1"));
    await waitFor(() => expect(db.settings.activeSceneId).toBe("s1"));
    await user.click(screen.getByRole("switch", { name: "Studio mode" }));
    await waitFor(() => expect(db.studioScene).toBe("s1"));
    expect(screen.getByAltText(/Preview · Scene 1/)).toBeInTheDocument();
    await user.click(within(screen.getByRole("list", { name: "Scenes" })).getByText("Scene 2"));
    await waitFor(() => expect(db.studioScene).not.toBe("s1"));
    expect(db.settings.activeSceneId).toBe("s1"); // still live
    await user.click(screen.getByRole("button", { name: "Transition →" }));
    await waitFor(() => expect(db.settings.activeSceneId).toBe(db.studioScene));
  });
});

describe("filters", () => {
  it("offers audio filters for a microphone and saves them", async () => {
    const { user, db } = await open(/Studio/);
    await user.click(within(await screen.findByRole("list", { name: "Layers" })).getByText("Microphone"));
    const add = screen.getByLabelText("Add filter");
    expect(within(add).queryByRole("option", { name: "Chroma key" })).toBeNull();
    await user.selectOptions(add, "noiseSuppression");
    await waitFor(() => expect(db.collections[0].scenes[0].items[1].filters).toEqual([{ kind: "noiseSuppression" }]));
  });

  it("offers video filters for a display and edits their values", async () => {
    const { user, db } = await open(/Studio/);
    await user.click(within(await screen.findByRole("list", { name: "Layers" })).getByText("Display capture"));
    await user.selectOptions(screen.getByLabelText("Add filter"), "chromaKey");
    await waitFor(() => expect(db.collections[0].scenes[0].items[0].filters[0].kind).toBe("chromaKey"));
    fireEvent.change(screen.getByLabelText("Chroma key Similarity (1–1000)"), { target: { value: "500" } });
    await user.click(screen.getByRole("button", { name: "Apply filters" }));
    await waitFor(() => expect(db.collections[0].scenes[0].items[0].filters[0]).toMatchObject({ similarity: 500 }));
  });
});

describe("audio tracks", () => {
  it("assigns a source to recording tracks in Pro mode", async () => {
    const { user, db } = await open(/Audio/, true);
    await user.click(await screen.findByRole("button", { name: "Microphone on track 2" }));
    await waitFor(() => expect(db.collections[0].scenes[0].items[1].audio.tracks).toBe(0b11));
  });
});
